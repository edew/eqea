//! cg_draw.c: draw all of the graphical elements during active (after
//! loading) gameplay: the status bar, the upper and lower corners, the
//! team overlay, the lagometer, center prints, the crosshair and its
//! names, votes, warmup, the scoreboard hand-off, and CG_DrawActive, the
//! 3D view and the 2D on top. The missionpack's CG_Text_* (the fonts of
//! cgDC) are here too.
//!
//! Found in the C (ub-patches/11 for the oracle, so it does the same):
//! - CG_Text_Width, CG_Text_Height and CG_Text_Paint index
//!   `font->glyphs[(int)*s]` with a signed char, so a byte of 0x80 or more
//!   indexes before the array. The port, like the patched C, takes the
//!   char as unsigned, as later id code and ioquake3 do.
//! - CG_DrawTeamOverlay indexes cg_weapons[MAX_WEAPONS] with the curWeapon
//!   a tinfo command gives, unchecked: one out of range draws the
//!   deferShader, as a weapon without an icon does.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::mem::zeroed;

/// q_shared.h's TINYCHAR_* (defined from SMALLCHAR_*, which bindgen
/// could not follow)
const TINYCHAR_WIDTH: c_int = SMALLCHAR_WIDTH;
const TINYCHAR_HEIGHT: c_int = SMALLCHAR_HEIGHT / 2;

/// `#ifdef MISSIONPACK a #else b #endif` for an expression
#[cfg(missionpack)]
macro_rules! mp_else {
    ($a:expr, $b:expr) => {
        $a
    };
}
#[cfg(not(missionpack))]
macro_rules! mp_else {
    ($a:expr, $b:expr) => {
        $b
    };
}

#[cfg(missionpack)]
#[no_mangle]
pub static mut menuScoreboard: *mut menuDef_t = null_mut();
#[cfg(not(missionpack))]
#[no_mangle]
pub static mut drawTeamOverlayModificationCount: c_int = -1;

#[no_mangle]
pub static mut sortedTeamPlayers: [c_int; TEAM_MAXOVERLAY as usize] = [0; TEAM_MAXOVERLAY as usize];
#[no_mangle]
pub static mut numSortedTeamPlayers: c_int = 0;

#[no_mangle]
pub static mut systemChat: [c_char; 256] = [0; 256];
#[no_mangle]
pub static mut teamChat1: [c_char; 256] = [0; 256];
#[no_mangle]
pub static mut teamChat2: [c_char; 256] = [0; 256];

/// The font CG_Text_* use for a scale
#[cfg(missionpack)]
unsafe fn text_font(scale: f32) -> *mut fontInfo_t {
    let mut font = addr_of_mut!(cgDC.Assets.textFont);
    if scale <= cg_smallFont.value {
        font = addr_of_mut!(cgDC.Assets.smallFont);
    } else if scale > cg_bigFont.value {
        font = addr_of_mut!(cgDC.Assets.bigFont);
    }
    font
}

/// `&font->glyphs[(int)*s]`, the char as unsigned (see the module comment)
#[cfg(missionpack)]
unsafe fn glyph_of(font: *mut fontInfo_t, s: *const c_char) -> *mut glyphInfo_t {
    addr_of_mut!((*font).glyphs[*s as u8 as usize])
}

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_Text_Width(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    // FIXME: see ui_main.c, same problem
    //	const unsigned char *s = text;
    let mut s = text;
    let font = text_font(scale);
    let useScale = scale * (*font).glyphScale;
    let mut out: f32 = 0.0;
    if !text.is_null() {
        let mut len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count = 0;
        while !s.is_null() && *s != 0 && count < len {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            } else {
                let glyph = glyph_of(font, s);
                out += (*glyph).xSkip as f32;
                s = s.add(1);
                count += 1;
            }
        }
    }
    c_ftoi(out * useScale)
}

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_Text_Height(text: *const c_char, scale: f32, limit: c_int) -> c_int {
    // TTimo: FIXME
    //	const unsigned char *s = text;
    let mut s = text;
    let font = text_font(scale);
    let useScale = scale * (*font).glyphScale;
    let mut max: f32 = 0.0;
    if !text.is_null() {
        let mut len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count = 0;
        while !s.is_null() && *s != 0 && count < len {
            if Q_IsColorString(s) {
                s = s.add(2);
                continue;
            } else {
                let glyph = glyph_of(font, s);
                if max < (*glyph).height as f32 {
                    max = (*glyph).height as f32;
                }
                s = s.add(1);
                count += 1;
            }
        }
    }
    c_ftoi(max * useScale)
}

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_Text_PaintChar(
    mut x: f32,
    mut y: f32,
    width: f32,
    height: f32,
    scale: f32,
    s: f32,
    t: f32,
    s2: f32,
    t2: f32,
    hShader: qhandle_t,
) {
    let mut w = width * scale;
    let mut h = height * scale;
    CG_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s, t, s2, t2, hShader);
}

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_Text_Paint(
    mut x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    adjust: f32,
    limit: c_int,
    style: c_int,
) {
    let mut newColor: vec4_t = [0.0; 4];
    let font = text_font(scale);
    let useScale = scale * (*font).glyphScale;
    if !text.is_null() {
        // TTimo: FIXME
        //		const unsigned char *s = text;
        let mut s = text;
        trap_R_SetColor(color);
        std::ptr::copy_nonoverlapping(color, newColor.as_mut_ptr(), 4);
        let mut len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        let mut count = 0;
        while !s.is_null() && *s != 0 && count < len {
            let glyph = glyph_of(font, s);
            //int yadj = Assets.textFont.glyphs[text[i]].bottom + Assets.textFont.glyphs[text[i]].top;
            //float yadj = scale * (Assets.textFont.glyphs[text[i]].imageHeight - Assets.textFont.glyphs[text[i]].height);
            if Q_IsColorString(s) {
                newColor = g_color_table[ColorIndex(*s.add(1) as c_int) as usize];
                newColor[3] = *color.add(3);
                trap_R_SetColor(newColor.as_ptr());
                s = s.add(2);
                continue;
            } else {
                let yadj = useScale * (*glyph).top as f32;
                if style == ITEM_TEXTSTYLE_SHADOWED as c_int || style == ITEM_TEXTSTYLE_SHADOWEDMORE as c_int {
                    let ofs = if style == ITEM_TEXTSTYLE_SHADOWED as c_int { 1 } else { 2 };
                    colorBlack[3] = newColor[3];
                    trap_R_SetColor(colorBlack.as_ptr());
                    CG_Text_PaintChar(
                        x + ofs as f32,
                        y - yadj + ofs as f32,
                        (*glyph).imageWidth as f32,
                        (*glyph).imageHeight as f32,
                        useScale,
                        (*glyph).s,
                        (*glyph).t,
                        (*glyph).s2,
                        (*glyph).t2,
                        (*glyph).glyph,
                    );
                    colorBlack[3] = 1.0;
                    trap_R_SetColor(newColor.as_ptr());
                }
                CG_Text_PaintChar(
                    x,
                    y - yadj,
                    (*glyph).imageWidth as f32,
                    (*glyph).imageHeight as f32,
                    useScale,
                    (*glyph).s,
                    (*glyph).t,
                    (*glyph).s2,
                    (*glyph).t2,
                    (*glyph).glyph,
                );
                // CG_DrawPic(x, y - yadj, scale * cgDC.Assets.textFont.glyphs[text[i]].imageWidth, scale * cgDC.Assets.textFont.glyphs[text[i]].imageHeight, cgDC.Assets.textFont.glyphs[text[i]].glyph);
                x += ((*glyph).xSkip as f32 * useScale) + adjust;
                s = s.add(1);
                count += 1;
            }
        }
        trap_R_SetColor(null());
    }
}

/// CG_DrawField: draws large numbers for status bar and powerups
#[cfg(not(missionpack))]
unsafe fn CG_DrawField(mut x: c_int, y: c_int, mut width: c_int, mut value: c_int) {
    let mut num = [0 as c_char; 16];

    if width < 1 {
        return;
    }

    // draw number string
    if width > 5 {
        width = 5;
    }

    match width {
        1 => {
            value = if value > 9 { 9 } else { value };
            value = if value < 0 { 0 } else { value };
        }
        2 => {
            value = if value > 99 { 99 } else { value };
            value = if value < -9 { -9 } else { value };
        }
        3 => {
            value = if value > 999 { 999 } else { value };
            value = if value < -99 { -99 } else { value };
        }
        4 => {
            value = if value > 9999 { 9999 } else { value };
            value = if value < -999 { -999 } else { value };
        }
        _ => {}
    }

    Com_sprintf(num.as_mut_ptr(), num.len() as c_int, c!("%i"), value);
    let mut l = strlen(num.as_ptr()) as c_int;
    if l > width {
        l = width;
    }
    x += 2 + CHAR_WIDTH as c_int * (width - l);

    let mut ptr = num.as_ptr();
    while *ptr != 0 && l != 0 {
        let frame = if *ptr == b'-' as c_char { STAT_MINUS as c_int } else { *ptr as c_int - '0' as c_int };

        CG_DrawPic(
            x as f32,
            y as f32,
            CHAR_WIDTH as f32,
            CHAR_HEIGHT as f32,
            cgs.media.numberShaders[frame as usize],
        );
        x += CHAR_WIDTH as c_int;
        ptr = ptr.add(1);
        l -= 1;
    }
}

/// CG_Draw3DModel
#[no_mangle]
pub unsafe extern "C" fn CG_Draw3DModel(
    mut x: f32,
    mut y: f32,
    mut w: f32,
    mut h: f32,
    model: qhandle_t,
    skin: qhandle_t,
    origin: *mut vec_t,
    angles: *mut vec_t,
) {
    if cg_draw3dIcons.integer == 0 || cg_drawIcons.integer == 0 {
        return;
    }

    CG_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    let mut refdef: refdef_t = std::mem::zeroed();

    let mut ent: refEntity_t = std::mem::zeroed();
    AnglesToAxis(angles, ent.axis.as_mut_ptr());
    VectorCopy(origin, ent.origin.as_mut_ptr());
    ent.hModel = model;
    ent.customSkin = skin;
    ent.renderfx = RF_NOSHADOW as c_int; // no stencil shadows

    refdef.rdflags = RDF_NOWORLDMODEL as c_int;

    AxisClear(refdef.viewaxis.as_mut_ptr());

    refdef.fov_x = 30.0;
    refdef.fov_y = 30.0;

    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    refdef.time = cg.time;

    trap_R_ClearScene();
    trap_R_AddRefEntityToScene(&ent);
    trap_R_RenderScene(&refdef);
}

/// CG_DrawHead: used for both the status bar and the scoreboard
#[no_mangle]
pub unsafe extern "C" fn CG_DrawHead(x: f32, y: f32, w: f32, h: f32, clientNum: c_int, headAngles: *mut vec_t) {
    let mut origin: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    let ci = addr_of_mut!(cgs.clientinfo[clientNum as usize]);

    if cg_draw3dIcons.integer != 0 {
        let cm = (*ci).headModel;
        if cm == 0 {
            return;
        }

        // offset the origin y and z to center the head
        trap_R_ModelBounds(cm, mins.as_mut_ptr(), maxs.as_mut_ptr());

        origin[2] = (-0.5 * (mins[2] + maxs[2]) as f64) as f32;
        origin[1] = (0.5 * (mins[1] + maxs[1]) as f64) as f32;

        // calculate distance so the head nearly fills the box
        // assume heads are taller than wide
        let len = (0.7 * (maxs[2] - mins[2]) as f64) as f32;
        origin[0] = (len as f64 / 0.268) as f32; // len / tan( fov/2 )

        // allow per-model tweaking
        VectorAdd(origin.as_ptr(), (*ci).headOffset.as_ptr(), origin.as_mut_ptr());

        CG_Draw3DModel(x, y, w, h, (*ci).headModel, (*ci).headSkin, origin.as_mut_ptr(), headAngles);
    } else if cg_drawIcons.integer != 0 {
        CG_DrawPic(x, y, w, h, (*ci).modelIcon);
    }

    // if they are deferred, draw a cross out
    if (*ci).deferred != 0 {
        CG_DrawPic(x, y, w, h, cgs.media.deferShader);
    }
}

unsafe fn item_index(item: *const gitem_t) -> usize {
    item.offset_from(addr_of!(bg_itemlist) as *const gitem_t) as usize
}

/// CG_DrawFlagModel: used for both the status bar and the scoreboard
#[no_mangle]
pub unsafe extern "C" fn CG_DrawFlagModel(x: f32, y: f32, w: f32, h: f32, team: c_int, force2D: qboolean) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    if force2D == 0 && cg_draw3dIcons.integer != 0 {
        VectorClear(angles.as_mut_ptr());

        let cm = cgs.media.redFlagModel;

        // offset the origin y and z to center the flag
        trap_R_ModelBounds(cm, mins.as_mut_ptr(), maxs.as_mut_ptr());

        origin[2] = (-0.5 * (mins[2] + maxs[2]) as f64) as f32;
        origin[1] = (0.5 * (mins[1] + maxs[1]) as f64) as f32;

        // calculate distance so the flag nearly fills the box
        // assume heads are taller than wide
        let len = (0.5 * (maxs[2] - mins[2]) as f64) as f32;
        origin[0] = (len as f64 / 0.268) as f32; // len / tan( fov/2 )

        angles[YAW] = (60.0 * (cg.time as f64 / 2000.0).sin()) as f32;

        let handle = if team == TEAM_RED as c_int {
            cgs.media.redFlagModel
        } else if team == TEAM_BLUE as c_int {
            cgs.media.blueFlagModel
        } else if team == TEAM_FREE as c_int {
            cgs.media.neutralFlagModel
        } else {
            return;
        };
        CG_Draw3DModel(x, y, w, h, handle, 0, origin.as_mut_ptr(), angles.as_mut_ptr());
    } else if cg_drawIcons.integer != 0 {
        let item = if team == TEAM_RED as c_int {
            BG_FindItemForPowerup(PW_REDFLAG)
        } else if team == TEAM_BLUE as c_int {
            BG_FindItemForPowerup(PW_BLUEFLAG)
        } else if team == TEAM_FREE as c_int {
            BG_FindItemForPowerup(PW_NEUTRALFLAG)
        } else {
            return;
        };
        if !item.is_null() {
            CG_DrawPic(x, y, w, h, cg_items[item_index(item)].icon);
        }
    }
}

/// CG_DrawStatusBarHead
#[cfg(not(missionpack))]
unsafe fn CG_DrawStatusBarHead(mut x: f32) {
    let mut angles: vec3_t = [0.0; 3];
    let size: f32;

    VectorClear(angles.as_mut_ptr());

    // In float throughout, as 1.32's cgame.qvm computes it (lcc's double is
    // a float, and cos is the engine's float trap): C's double arithmetic
    // puts size and x an ulp to the other side of an integer now and then,
    // and CG_Draw3DModel's viewport moves a pixel (four.dm_68 frames 125,
    // 409 and 586). The module emulates the QVM.
    if cg.damageTime != 0.0 && cg.time as f32 - cg.damageTime < DAMAGE_TIME as f32 {
        let frac: f32 = (cg.time as f32 - cg.damageTime) / DAMAGE_TIME as f32;
        size = ICON_SIZE as f32 * 1.25 * (1.5 - frac * 0.5);

        let stretch = size - ICON_SIZE as f32 * 1.25;
        // kick in the direction of damage
        x -= stretch * 0.5 + cg.damageX * stretch * 0.5;

        cg.headStartYaw = 180.0 + cg.damageX * 45.0;

        cg.headEndYaw = 180.0 + 20.0 * cos_qvm(crandom_qvm() * M_PI as f32);
        cg.headEndPitch = 5.0 * cos_qvm(crandom_qvm() * M_PI as f32);

        cg.headStartTime = cg.time;
        cg.headEndTime = c_ftoi(cg.time.wrapping_add(100) as f32 + random() * 2000.0);
    } else {
        if cg.time >= cg.headEndTime {
            // select a new head angle
            cg.headStartYaw = cg.headEndYaw;
            cg.headStartPitch = cg.headEndPitch;
            cg.headStartTime = cg.headEndTime;
            cg.headEndTime = c_ftoi(cg.time.wrapping_add(100) as f32 + random() * 2000.0);

            cg.headEndYaw = 180.0 + 20.0 * cos_qvm(crandom_qvm() * M_PI as f32);
            cg.headEndPitch = 5.0 * cos_qvm(crandom_qvm() * M_PI as f32);
        }

        size = ICON_SIZE as f32 * 1.25;
    }

    // if the server was frozen for a while we may have a bad head start time
    if cg.headStartTime > cg.time {
        cg.headStartTime = cg.time;
    }

    let mut frac: f32 = cg.time.wrapping_sub(cg.headStartTime) as f32
        / cg.headEndTime.wrapping_sub(cg.headStartTime) as f32;
    frac = frac * frac * (3.0 - 2.0 * frac);
    angles[YAW] = cg.headStartYaw + (cg.headEndYaw - cg.headStartYaw) * frac;
    angles[PITCH] = cg.headStartPitch + (cg.headEndPitch - cg.headStartPitch) * frac;

    CG_DrawHead(x, 480.0 - size, size, size, (*cg.snap).ps.clientNum, angles.as_mut_ptr());
}

/// CG_DrawStatusBarFlag
#[cfg(not(missionpack))]
unsafe fn CG_DrawStatusBarFlag(x: f32, team: c_int) {
    CG_DrawFlagModel(
        x,
        (480 - ICON_SIZE) as f32,
        ICON_SIZE as f32,
        ICON_SIZE as f32,
        team,
        qfalse,
    );
}

/// CG_DrawTeamBackground
#[no_mangle]
pub unsafe extern "C" fn CG_DrawTeamBackground(x: c_int, y: c_int, w: c_int, h: c_int, alpha: f32, team: c_int) {
    let mut hcolor: vec4_t = [0.0; 4];

    hcolor[3] = alpha;
    if team == TEAM_RED as c_int {
        hcolor[0] = 1.0;
        hcolor[1] = 0.0;
        hcolor[2] = 0.0;
    } else if team == TEAM_BLUE as c_int {
        hcolor[0] = 0.0;
        hcolor[1] = 0.0;
        hcolor[2] = 1.0;
    } else {
        return;
    }
    trap_R_SetColor(hcolor.as_ptr());
    CG_DrawPic(x as f32, y as f32, w as f32, h as f32, cgs.media.teamStatusBar);
    trap_R_SetColor(null());
}

#[cfg(not(missionpack))]
static mut CG_DrawStatusBar_colors: [[f32; 4]; 4] = [
    //		{ 0.2, 1.0, 0.2, 1.0 } , { 1.0, 0.2, 0.2, 1.0 }, {0.5, 0.5, 0.5, 1} };
    [1.0, 0.69, 0.0, 1.0], // normal
    [1.0, 0.2, 0.2, 1.0],  // low health
    [0.5, 0.5, 0.5, 1.0],  // weapon firing
    [1.0, 1.0, 1.0, 1.0],  // health > 100
];

/// CG_DrawStatusBar
#[cfg(not(missionpack))]
unsafe fn CG_DrawStatusBar() {
    let colors = addr_of_mut!(CG_DrawStatusBar_colors) as *mut [f32; 4];
    let mut hcolor: vec4_t = [0.0; 4];
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let icon_x = (CHAR_WIDTH * 3 + TEXT_ICON_SPACE) as f32;

    if cg_drawStatus.integer == 0 {
        return;
    }

    // draw the team background
    CG_DrawTeamBackground(0, 420, 640, 60, 0.33, (*cg.snap).ps.persistant[PERS_TEAM as usize]);

    let cent = addr_of_mut!(cg_entities[(*cg.snap).ps.clientNum as usize]);
    let ps = addr_of_mut!((*cg.snap).ps);

    VectorClear(angles.as_mut_ptr());

    // draw any 3D icons first, so the changes back to 2D are minimized
    if (*cent).currentState.weapon != 0 && cg_weapons[(*cent).currentState.weapon as usize].ammoModel != 0 {
        origin[0] = 70.0;
        origin[1] = 0.0;
        origin[2] = 0.0;
        angles[YAW] = (90.0 + 20.0 * (cg.time as f64 / 1000.0).sin()) as f32;
        CG_Draw3DModel(
            icon_x,
            432.0,
            ICON_SIZE as f32,
            ICON_SIZE as f32,
            cg_weapons[(*cent).currentState.weapon as usize].ammoModel,
            0,
            origin.as_mut_ptr(),
            angles.as_mut_ptr(),
        );
    }

    CG_DrawStatusBarHead((185 + CHAR_WIDTH * 3 + TEXT_ICON_SPACE) as f32);

    let flag_x = (185 + CHAR_WIDTH * 3 + TEXT_ICON_SPACE + ICON_SIZE) as f32;
    if cg.predictedPlayerState.powerups[PW_REDFLAG as usize] != 0 {
        CG_DrawStatusBarFlag(flag_x, TEAM_RED as c_int);
    } else if cg.predictedPlayerState.powerups[PW_BLUEFLAG as usize] != 0 {
        CG_DrawStatusBarFlag(flag_x, TEAM_BLUE as c_int);
    } else if cg.predictedPlayerState.powerups[PW_NEUTRALFLAG as usize] != 0 {
        CG_DrawStatusBarFlag(flag_x, TEAM_FREE as c_int);
    }

    if (*ps).stats[STAT_ARMOR as usize] != 0 {
        origin[0] = 90.0;
        origin[1] = 0.0;
        origin[2] = -10.0;
        angles[YAW] = (((cg.time & 2047) * 360) as f64 / 2048.0) as f32;
        CG_Draw3DModel(
            (370 + CHAR_WIDTH * 3 + TEXT_ICON_SPACE) as f32,
            432.0,
            ICON_SIZE as f32,
            ICON_SIZE as f32,
            cgs.media.armorModel,
            0,
            origin.as_mut_ptr(),
            angles.as_mut_ptr(),
        );
    }
    //
    // ammo
    //
    if (*cent).currentState.weapon != 0 {
        let value = (*ps).ammo[(*cent).currentState.weapon as usize];
        if value > -1 {
            let color = if cg.predictedPlayerState.weaponstate == WEAPON_FIRING as c_int
                && cg.predictedPlayerState.weaponTime > 100
            {
                // draw as dark grey when reloading
                2 // dark grey
            } else if value >= 0 {
                0 // green
            } else {
                1 // red
            };
            trap_R_SetColor((*colors.add(color)).as_ptr());

            CG_DrawField(0, 432, 3, value);
            trap_R_SetColor(null());

            // if we didn't draw a 3D icon, draw a 2D icon for ammo
            if cg_draw3dIcons.integer == 0 && cg_drawIcons.integer != 0 {
                let icon = cg_weapons[cg.predictedPlayerState.weapon as usize].ammoIcon;
                if icon != 0 {
                    CG_DrawPic(icon_x, 432.0, ICON_SIZE as f32, ICON_SIZE as f32, icon);
                }
            }
        }
    }

    //
    // health
    //
    let value = (*ps).stats[STAT_HEALTH as usize];
    if value > 100 {
        trap_R_SetColor((*colors.add(3)).as_ptr()); // white
    } else if value > 25 {
        trap_R_SetColor((*colors.add(0)).as_ptr()); // green
    } else if value > 0 {
        let color = (cg.time >> 8) & 1; // flash
        trap_R_SetColor((*colors.add(color as usize)).as_ptr());
    } else {
        trap_R_SetColor((*colors.add(1)).as_ptr()); // red
    }

    // stretch the health up when taking damage
    CG_DrawField(185, 432, 3, value);
    CG_ColorForHealth(hcolor.as_mut_ptr());
    trap_R_SetColor(hcolor.as_ptr());

    //
    // armor
    //
    let value = (*ps).stats[STAT_ARMOR as usize];
    if value > 0 {
        trap_R_SetColor((*colors.add(0)).as_ptr());
        CG_DrawField(370, 432, 3, value);
        trap_R_SetColor(null());
        // if we didn't draw a 3D icon, draw a 2D icon for armor
        if cg_draw3dIcons.integer == 0 && cg_drawIcons.integer != 0 {
            CG_DrawPic(
                (370 + CHAR_WIDTH * 3 + TEXT_ICON_SPACE) as f32,
                432.0,
                ICON_SIZE as f32,
                ICON_SIZE as f32,
                cgs.media.armorIcon,
            );
        }
    }
}

/*
===========================================================================================

  UPPER RIGHT CORNER

===========================================================================================
*/

/// CG_DrawAttacker
unsafe fn CG_DrawAttacker(mut y: f32) -> f32 {
    let mut angles: vec3_t = [0.0; 3];

    if cg.predictedPlayerState.stats[STAT_HEALTH as usize] <= 0 {
        return y;
    }

    if cg.attackerTime == 0 {
        return y;
    }

    let clientNum = cg.predictedPlayerState.persistant[PERS_ATTACKER as usize];
    if clientNum < 0 || clientNum >= MAX_CLIENTS as c_int || clientNum == (*cg.snap).ps.clientNum {
        return y;
    }

    let t = cg.time.wrapping_sub(cg.attackerTime);
    if t > ATTACKER_HEAD_TIME as c_int {
        cg.attackerTime = 0;
        return y;
    }

    let size = (ICON_SIZE as f64 * 1.25) as f32;

    angles[PITCH] = 0.0;
    angles[YAW] = 180.0;
    angles[ROLL] = 0.0;
    CG_DrawHead(640.0 - size, y, size, size, clientNum, angles.as_mut_ptr());

    let info = CG_ConfigString(CS_PLAYERS as c_int + clientNum);
    let name = Info_ValueForKey(info, c!("n"));
    y += size;
    CG_DrawBigString(
        640 - Q_PrintStrlen(name).wrapping_mul(BIGCHAR_WIDTH as c_int),
        c_ftoi(y),
        name,
        0.5,
    );

    y + BIGCHAR_HEIGHT as f32 + 2.0
}

/// CG_DrawSnapshot
unsafe fn CG_DrawSnapshot(y: f32) -> f32 {
    let s = va(
        c!("time:%i snap:%i cmd:%i"),
        (*cg.snap).serverTime,
        cg.latestSnapshotNum,
        cgs.serverCommandSequence,
    );
    let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;

    CG_DrawBigString(635 - w, c_ftoi(y + 2.0), s, 1.0);

    y + BIGCHAR_HEIGHT as f32 + 4.0
}

const FPS_FRAMES: c_int = 4;
// CG_DrawFPS's statics, named as the C's: the lockstep finds them by name
// (#[used] on these function statics: it keeps LLVM from reshaping them,
// as it did firstTime, a flag, into a bool of its own)
#[used]
static mut previousTimes: [c_int; FPS_FRAMES as usize] = [0; FPS_FRAMES as usize];
#[used]
static mut index: c_int = 0;
#[used]
static mut previous: c_int = 0;

/// CG_DrawFPS
unsafe fn CG_DrawFPS(y: f32) -> f32 {
    // don't use serverTime, because that will be drifting to
    // correct for internet lag changes, timescales, timedemos, etc
    let t = trap_Milliseconds();
    let frameTime = t.wrapping_sub(previous);
    previous = t;

    previousTimes[(index % FPS_FRAMES) as usize] = frameTime;
    index = index.wrapping_add(1);
    if index > FPS_FRAMES {
        // average multiple frames together to smooth changes out a bit
        let mut total: c_int = 0;
        for i in 0..FPS_FRAMES as usize {
            total = total.wrapping_add(previousTimes[i]);
        }
        if total == 0 {
            total = 1;
        }
        let fps = (1000 * FPS_FRAMES).wrapping_div(total);

        let s = va(c!("%ifps"), fps);
        let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;

        CG_DrawBigString(635 - w, c_ftoi(y + 2.0), s, 1.0);
    }

    y + BIGCHAR_HEIGHT as f32 + 4.0
}

/// CG_DrawTimer
unsafe fn CG_DrawTimer(y: f32) -> f32 {
    let msec = cg.time.wrapping_sub(cgs.levelStartTime);

    let mut seconds = msec / 1000;
    let mins = seconds / 60;
    seconds -= mins * 60;
    let tens = seconds / 10;
    seconds -= tens * 10;

    let s = va(c!("%i:%i%i"), mins, tens, seconds);
    let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;

    CG_DrawBigString(635 - w, c_ftoi(y + 2.0), s, 1.0);

    y + BIGCHAR_HEIGHT as f32 + 4.0
}

/// CG_DrawTeamOverlay
unsafe fn CG_DrawTeamOverlay(mut y: f32, right: qboolean, upper: qboolean) -> f32 {
    let mut hcolor: vec4_t;
    let mut st = [0 as c_char; 16];
    let tw = TINYCHAR_WIDTH as c_int;
    let th = TINYCHAR_HEIGHT as c_int;
    let myteam = (*cg.snap).ps.persistant[PERS_TEAM as usize];

    if cg_drawTeamOverlay.integer == 0 {
        return y;
    }

    if myteam != TEAM_RED as c_int && myteam != TEAM_BLUE as c_int {
        return y; // Not on any team
    }

    let mut plyrs = 0;

    // max player name width
    let mut pwidth = 0;
    let count = if numSortedTeamPlayers > 8 { 8 } else { numSortedTeamPlayers };
    for i in 0..count.max(0) as usize {
        let ci = addr_of_mut!(cgs.clientinfo[sortedTeamPlayers[i] as usize]);
        if (*ci).infoValid != 0 && (*ci).team as c_int == myteam {
            plyrs += 1;
            let len = CG_DrawStrlen((*ci).name.as_ptr());
            if len > pwidth {
                pwidth = len;
            }
        }
    }

    if plyrs == 0 {
        return y;
    }

    if pwidth > TEAM_OVERLAY_MAXNAME_WIDTH as c_int {
        pwidth = TEAM_OVERLAY_MAXNAME_WIDTH as c_int;
    }

    // max location name width
    let mut lwidth = 0;
    for i in 1..MAX_LOCATIONS as c_int {
        let p = CG_ConfigString(CS_LOCATIONS as c_int + i);
        if !p.is_null() && *p != 0 {
            let len = CG_DrawStrlen(p);
            if len > lwidth {
                lwidth = len;
            }
        }
    }

    if lwidth > TEAM_OVERLAY_MAXLOCATION_WIDTH as c_int {
        lwidth = TEAM_OVERLAY_MAXLOCATION_WIDTH as c_int;
    }

    let w = (pwidth + lwidth + 4 + 7) * tw;

    let x = if right != 0 { 640 - w } else { 0 };

    let h = plyrs * th;

    let ret_y: c_int;
    if upper != 0 {
        ret_y = c_ftoi(y + h as f32);
    } else {
        y -= h as f32;
        ret_y = c_ftoi(y);
    }

    if myteam == TEAM_RED as c_int {
        hcolor = [1.0, 0.0, 0.0, 0.33];
    } else {
        // if ( cg.snap->ps.persistant[PERS_TEAM] == TEAM_BLUE )
        hcolor = [0.0, 0.0, 1.0, 0.33];
    }
    trap_R_SetColor(hcolor.as_ptr());
    CG_DrawPic(x as f32, y, w as f32, h as f32, cgs.media.teamStatusBar);
    trap_R_SetColor(null());

    for i in 0..count.max(0) as usize {
        let ci = addr_of_mut!(cgs.clientinfo[sortedTeamPlayers[i] as usize]);
        if (*ci).infoValid != 0 && (*ci).team as c_int == myteam {
            hcolor = [1.0; 4];

            let mut xx = x + tw;

            CG_DrawStringExt(
                xx,
                c_ftoi(y),
                (*ci).name.as_ptr(),
                hcolor.as_ptr(),
                qfalse,
                qfalse,
                tw,
                th,
                TEAM_OVERLAY_MAXNAME_WIDTH as c_int,
            );

            if lwidth != 0 {
                let mut p = CG_ConfigString(CS_LOCATIONS as c_int + (*ci).location);
                if p.is_null() || *p == 0 {
                    p = c!("unknown");
                }
                let mut len = CG_DrawStrlen(p);
                if len > lwidth {
                    len = lwidth;
                }
                let _ = len;

                //				xx = x + TINYCHAR_WIDTH * 2 + TINYCHAR_WIDTH * pwidth +
                //					((lwidth/2 - len/2) * TINYCHAR_WIDTH);
                xx = x + tw * 2 + tw * pwidth;
                CG_DrawStringExt(
                    xx,
                    c_ftoi(y),
                    p,
                    hcolor.as_ptr(),
                    qfalse,
                    qfalse,
                    tw,
                    th,
                    TEAM_OVERLAY_MAXLOCATION_WIDTH as c_int,
                );
            }

            CG_GetColorForHealth((*ci).health, (*ci).armor, hcolor.as_mut_ptr());

            Com_sprintf(st.as_mut_ptr(), st.len() as c_int, c!("%3i %3i"), (*ci).health, (*ci).armor);

            xx = x + tw * 3 + tw * pwidth + tw * lwidth;

            CG_DrawStringExt(xx, c_ftoi(y), st.as_ptr(), hcolor.as_ptr(), qfalse, qfalse, tw, th, 0);

            // draw weapon icon
            xx += tw * 3;

            let wi = (*ci).curWeapon;
            if wi >= 0 && wi < MAX_WEAPONS as c_int && cg_weapons[wi as usize].weaponIcon != 0 {
                CG_DrawPic(xx as f32, y, tw as f32, th as f32, cg_weapons[wi as usize].weaponIcon);
            } else {
                CG_DrawPic(xx as f32, y, tw as f32, th as f32, cgs.media.deferShader);
            }

            // Draw powerup icons
            if right != 0 {
                xx = x;
            } else {
                xx = x + w - tw;
            }
            for j in 0..=PW_NUM_POWERUPS as c_int {
                if (*ci).powerups & (1 << j) != 0 {
                    let item = BG_FindItemForPowerup(j as powerup_t);

                    if !item.is_null() {
                        CG_DrawPic(xx as f32, y, tw as f32, th as f32, trap_R_RegisterShader((*item).icon));
                        if right != 0 {
                            xx -= tw;
                        } else {
                            xx += tw;
                        }
                    }
                }
            }

            y += th as f32;
        }
    }

    ret_y as f32
    //#endif
}

/// CG_DrawUpperRight
unsafe fn CG_DrawUpperRight() {
    let mut y: f32 = 0.0;

    if cgs.gametype >= GT_TEAM && cg_drawTeamOverlay.integer == 1 {
        y = CG_DrawTeamOverlay(y, qtrue, qtrue);
    }
    if cg_drawSnapshot.integer != 0 {
        y = CG_DrawSnapshot(y);
    }
    if cg_drawFPS.integer != 0 {
        y = CG_DrawFPS(y);
    }
    if cg_drawTimer.integer != 0 {
        y = CG_DrawTimer(y);
    }
    if cg_drawAttacker.integer != 0 {
        y = CG_DrawAttacker(y);
    }
    let _ = y;
}

/*
===========================================================================================

  LOWER RIGHT CORNER

===========================================================================================
*/

/// CG_DrawScores: draw the small two score display
#[cfg(not(missionpack))]
unsafe fn CG_DrawScores(mut y: f32) -> f32 {
    let s1 = cgs.scores1;
    let mut s2 = cgs.scores2;
    let bh = BIGCHAR_HEIGHT as c_int;
    let bw = BIGCHAR_WIDTH as c_int;

    y -= (bh + 8) as f32;

    let mut y1 = y;

    // a box: x, y-4, w, BIGCHAR_HEIGHT+8
    let fill = |x: c_int, w: c_int, color: &vec4_t| {
        CG_FillRect(x as f32, y - 4.0, w as f32, (bh + 8) as f32, color.as_ptr());
    };
    let select = |x: c_int, w: c_int| {
        CG_DrawPic(x as f32, y - 4.0, w as f32, (bh + 8) as f32, cgs.media.selectShader);
    };

    // draw from the right side to left
    if cgs.gametype >= GT_TEAM {
        let mut x = 640;
        let mut color: vec4_t = [0.0, 0.0, 1.0, 0.33];
        let mut s = va(c!("%2i"), s2);
        let mut w = CG_DrawStrlen(s) * bw + 8;
        x -= w;
        fill(x, w, &color);
        if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_BLUE as c_int {
            select(x, w);
        }
        CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);

        if cgs.gametype == GT_CTF {
            // Display flag status
            let item = BG_FindItemForPowerup(PW_BLUEFLAG);

            if !item.is_null() {
                y1 = y - bh as f32 - 8.0;
                if cgs.blueflag >= 0 && cgs.blueflag <= 2 {
                    CG_DrawPic(
                        x as f32,
                        y1 - 4.0,
                        w as f32,
                        (bh + 8) as f32,
                        cgs.media.blueFlagShader[cgs.blueflag as usize],
                    );
                }
            }
        }
        color = [1.0, 0.0, 0.0, 0.33];
        s = va(c!("%2i"), s1);
        w = CG_DrawStrlen(s) * bw + 8;
        x -= w;
        fill(x, w, &color);
        if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_RED as c_int {
            select(x, w);
        }
        CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);

        if cgs.gametype == GT_CTF {
            // Display flag status
            let item = BG_FindItemForPowerup(PW_REDFLAG);

            if !item.is_null() {
                y1 = y - bh as f32 - 8.0;
                if cgs.redflag >= 0 && cgs.redflag <= 2 {
                    CG_DrawPic(
                        x as f32,
                        y1 - 4.0,
                        w as f32,
                        (bh + 8) as f32,
                        cgs.media.redFlagShader[cgs.redflag as usize],
                    );
                }
            }
        }

        let v = if cgs.gametype >= GT_CTF { cgs.capturelimit } else { cgs.fraglimit };
        if v != 0 {
            s = va(c!("%2i"), v);
            w = CG_DrawStrlen(s) * bw + 8;
            x -= w;
            CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);
        }
    } else {
        let mut x = 640;
        let score = (*cg.snap).ps.persistant[PERS_SCORE as usize];
        let spectator = (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int;

        // always show your score in the second box if not in first place
        if s1 != score {
            s2 = score;
        }
        if s2 != SCORE_NOT_PRESENT as c_int {
            let s = va(c!("%2i"), s2);
            let w = CG_DrawStrlen(s) * bw + 8;
            x -= w;
            if !spectator && score == s2 && score != s1 {
                fill(x, w, &[1.0, 0.0, 0.0, 0.33]);
                select(x, w);
            } else {
                fill(x, w, &[0.5, 0.5, 0.5, 0.33]);
            }
            CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);
        }

        // first place
        if s1 != SCORE_NOT_PRESENT as c_int {
            let s = va(c!("%2i"), s1);
            let w = CG_DrawStrlen(s) * bw + 8;
            x -= w;
            if !spectator && score == s1 {
                fill(x, w, &[0.0, 0.0, 1.0, 0.33]);
                select(x, w);
            } else {
                fill(x, w, &[0.5, 0.5, 0.5, 0.33]);
            }
            CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);
        }

        if cgs.fraglimit != 0 {
            let s = va(c!("%2i"), cgs.fraglimit);
            let w = CG_DrawStrlen(s) * bw + 8;
            x -= w;
            CG_DrawBigString(x + 4, c_ftoi(y), s, 1.0);
        }
    }

    y1 - 8.0
}

#[cfg(not(missionpack))]
static mut CG_DrawPowerups_colors: [[f32; 4]; 2] = [[0.2, 1.0, 0.2, 1.0], [1.0, 0.2, 0.2, 1.0]];

/// CG_DrawPowerups
#[cfg(not(missionpack))]
unsafe fn CG_DrawPowerups(mut y: f32) -> f32 {
    let mut sorted = [0 as c_int; MAX_POWERUPS as usize];
    let mut sortedTime = [0 as c_int; MAX_POWERUPS as usize];
    let colors = addr_of_mut!(CG_DrawPowerups_colors) as *mut [f32; 4];

    let ps = addr_of_mut!((*cg.snap).ps);

    if (*ps).stats[STAT_HEALTH as usize] <= 0 {
        return y;
    }

    // sort the list by time remaining
    let mut active: c_int = 0;
    for i in 0..MAX_POWERUPS as c_int {
        if (*ps).powerups[i as usize] == 0 {
            continue;
        }
        let t = (*ps).powerups[i as usize].wrapping_sub(cg.time);
        // ZOID--don't draw if the power up has unlimited time (999 seconds)
        // This is true of the CTF flags
        if t < 0 || t > 999000 {
            continue;
        }

        // insert into the list
        let mut j: c_int = 0;
        while j < active {
            if sortedTime[j as usize] >= t {
                let mut k = active - 1;
                while k >= j {
                    sorted[(k + 1) as usize] = sorted[k as usize];
                    sortedTime[(k + 1) as usize] = sortedTime[k as usize];
                    k -= 1;
                }
                break;
            }
            j += 1;
        }
        sorted[j as usize] = i;
        sortedTime[j as usize] = t;
        active += 1;
    }

    // draw the icons and timers
    let x = 640 - ICON_SIZE as c_int - CHAR_WIDTH as c_int * 2;
    for i in 0..active as usize {
        let item = BG_FindItemForPowerup(sorted[i] as powerup_t);

        if !item.is_null() {
            let color = 1;

            y -= ICON_SIZE as f32;

            trap_R_SetColor((*colors.add(color)).as_ptr());
            CG_DrawField(x, c_ftoi(y), 2, sortedTime[i] / 1000);

            let t = (*ps).powerups[sorted[i] as usize];
            if t.wrapping_sub(cg.time) >= POWERUP_BLINKS as c_int * POWERUP_BLINK_TIME as c_int {
                trap_R_SetColor(null());
            } else {
                let mut f: f32 = t.wrapping_sub(cg.time) as f32 / POWERUP_BLINK_TIME as f32;
                f -= c_ftoi(f) as f32;
                let modulate: vec4_t = [f; 4];
                trap_R_SetColor(modulate.as_ptr());
            }

            let size: f32;
            if cg.powerupActive == sorted[i] && cg.time.wrapping_sub(cg.powerupTime) < PULSE_TIME as c_int {
                let f = (1.0 - ((cg.time as f32 - cg.powerupTime as f32) / PULSE_TIME as f32) as f64) as f32;
                size = (ICON_SIZE as f64 * (1.0 + (PULSE_SCALE - 1.0) * f as f64)) as f32;
            } else {
                size = ICON_SIZE as f32;
            }

            CG_DrawPic(
                640.0 - size,
                y + (ICON_SIZE / 2) as f32 - size / 2.0,
                size,
                size,
                trap_R_RegisterShader((*item).icon),
            );
        }
    }
    trap_R_SetColor(null());

    y
}

/// CG_DrawLowerRight
#[cfg(not(missionpack))]
unsafe fn CG_DrawLowerRight() {
    let mut y: f32 = (480 - ICON_SIZE) as f32;

    if cgs.gametype >= GT_TEAM && cg_drawTeamOverlay.integer == 2 {
        y = CG_DrawTeamOverlay(y, qtrue, qfalse);
    }

    y = CG_DrawScores(y);
    CG_DrawPowerups(y);
}

/// CG_DrawPickupItem
#[cfg(not(missionpack))]
unsafe fn CG_DrawPickupItem(mut y: c_int) -> c_int {
    if (*cg.snap).ps.stats[STAT_HEALTH as usize] <= 0 {
        return y;
    }

    y -= ICON_SIZE as c_int;

    let value = cg.itemPickup;
    if value != 0 {
        let fadeColor = CG_FadeColor(cg.itemPickupTime, 3000);
        if !fadeColor.is_null() {
            CG_RegisterItemVisuals(value);
            trap_R_SetColor(fadeColor);
            CG_DrawPic(8.0, y as f32, ICON_SIZE as f32, ICON_SIZE as f32, cg_items[value as usize].icon);
            CG_DrawBigString(
                ICON_SIZE as c_int + 16,
                y + (ICON_SIZE as c_int / 2 - BIGCHAR_HEIGHT as c_int / 2),
                bg_itemlist[value as usize].pickup_name,
                *fadeColor,
            );
            trap_R_SetColor(null());
        }
    }

    y
}

/// CG_DrawLowerLeft
#[cfg(not(missionpack))]
unsafe fn CG_DrawLowerLeft() {
    let mut y: f32 = (480 - ICON_SIZE) as f32;

    if cgs.gametype >= GT_TEAM && cg_drawTeamOverlay.integer == 3 {
        y = CG_DrawTeamOverlay(y, qfalse, qfalse);
    }

    CG_DrawPickupItem(c_ftoi(y));
}

//===========================================================================================

/// CG_DrawTeamInfo
#[cfg(not(missionpack))]
unsafe fn CG_DrawTeamInfo() {
    let mut hcolor: vec4_t;
    const CHATLOC_Y: c_int = 420; // bottom end
    const CHATLOC_X: c_int = 0;
    let th = TINYCHAR_HEIGHT as c_int;
    let tw = TINYCHAR_WIDTH as c_int;

    let chatHeight = if cg_teamChatHeight.integer < TEAMCHAT_HEIGHT as c_int {
        cg_teamChatHeight.integer
    } else {
        TEAMCHAT_HEIGHT as c_int
    };
    if chatHeight <= 0 {
        return; // disabled
    }

    if cgs.teamLastChatPos != cgs.teamChatPos {
        if cg.time.wrapping_sub(cgs.teamChatMsgTimes[(cgs.teamLastChatPos % chatHeight) as usize])
            > cg_teamChatTime.integer
        {
            cgs.teamLastChatPos = cgs.teamLastChatPos.wrapping_add(1);
        }

        let h = cgs.teamChatPos.wrapping_sub(cgs.teamLastChatPos).wrapping_mul(th);

        let mut w = 0;

        let mut i = cgs.teamLastChatPos;
        while i < cgs.teamChatPos {
            let len = CG_DrawStrlen(cgs.teamChatMsgs[(i % chatHeight) as usize].as_ptr());
            if len > w {
                w = len;
            }
            i += 1;
        }
        w *= tw;
        w += tw * 2;
        let _ = w;

        let team = (*cg.snap).ps.persistant[PERS_TEAM as usize];
        if team == TEAM_RED as c_int {
            hcolor = [1.0, 0.0, 0.0, 0.33];
        } else if team == TEAM_BLUE as c_int {
            hcolor = [0.0, 0.0, 1.0, 0.33];
        } else {
            hcolor = [0.0, 1.0, 0.0, 0.33];
        }

        trap_R_SetColor(hcolor.as_ptr());
        CG_DrawPic(CHATLOC_X as f32, (CHATLOC_Y - h) as f32, 640.0, h as f32, cgs.media.teamStatusBar);
        trap_R_SetColor(null());

        hcolor = [1.0; 4];

        let mut i = cgs.teamChatPos - 1;
        while i >= cgs.teamLastChatPos {
            CG_DrawStringExt(
                CHATLOC_X + tw,
                CHATLOC_Y - (cgs.teamChatPos - i) * th,
                cgs.teamChatMsgs[(i % chatHeight) as usize].as_ptr(),
                hcolor.as_ptr(),
                qfalse,
                qfalse,
                tw,
                th,
                0,
            );
            i -= 1;
        }
    }
}

/// CG_DrawHoldableItem
#[cfg(not(missionpack))]
unsafe fn CG_DrawHoldableItem() {
    let value = (*cg.snap).ps.stats[STAT_HOLDABLE_ITEM as usize];
    if value != 0 {
        CG_RegisterItemVisuals(value);
        CG_DrawPic(
            (640 - ICON_SIZE) as f32,
            ((SCREEN_HEIGHT - ICON_SIZE) / 2) as f32,
            ICON_SIZE as f32,
            ICON_SIZE as f32,
            cg_items[value as usize].icon,
        );
    }
}

/// CG_DrawReward
unsafe fn CG_DrawReward() {
    let mut buf = [0 as c_char; 32];

    if cg_drawRewards.integer == 0 {
        return;
    }

    let mut color = CG_FadeColor(cg.rewardTime, REWARD_TIME as c_int);
    if color.is_null() {
        if cg.rewardStack > 0 {
            for i in 0..cg.rewardStack as usize {
                cg.rewardSound[i] = cg.rewardSound[i + 1];
                cg.rewardShader[i] = cg.rewardShader[i + 1];
                cg.rewardCount[i] = cg.rewardCount[i + 1];
            }
            cg.rewardTime = cg.time;
            cg.rewardStack -= 1;
            color = CG_FadeColor(cg.rewardTime, REWARD_TIME as c_int);
            trap_S_StartLocalSound(cg.rewardSound[0], CHAN_ANNOUNCER as c_int);
        } else {
            return;
        }
    }

    trap_R_SetColor(color);

    /*
    count = cg.rewardCount[0]/10;				// number of big rewards to draw

    if (count) {
        y = 4;
        x = 320 - count * ICON_SIZE;
        for ( i = 0 ; i < count ; i++ ) {
            CG_DrawPic( x, y, (ICON_SIZE*2)-4, (ICON_SIZE*2)-4, cg.rewardShader[0] );
            x += (ICON_SIZE*2);
        }
    }

    count = cg.rewardCount[0] - count*10;		// number of small rewards to draw
    */

    if cg.rewardCount[0] >= 10 {
        let y: f32 = 56.0;
        let mut x: f32 = (320 - ICON_SIZE / 2) as f32;
        CG_DrawPic(x, y, (ICON_SIZE - 4) as f32, (ICON_SIZE - 4) as f32, cg.rewardShader[0]);
        Com_sprintf(buf.as_mut_ptr(), buf.len() as c_int, c!("%d"), cg.rewardCount[0]);
        x = ((SCREEN_WIDTH as c_int - SMALLCHAR_WIDTH as c_int * CG_DrawStrlen(buf.as_ptr())) / 2) as f32;
        CG_DrawStringExt(
            c_ftoi(x),
            c_ftoi(y + ICON_SIZE as f32),
            buf.as_ptr(),
            color,
            qfalse,
            qtrue,
            SMALLCHAR_WIDTH as c_int,
            SMALLCHAR_HEIGHT as c_int,
            0,
        );
    } else {
        let count = cg.rewardCount[0];

        let y: f32 = 56.0;
        let mut x: f32 = (320 - count.wrapping_mul(ICON_SIZE as c_int) / 2) as f32;
        for _ in 0..count.max(0) {
            CG_DrawPic(x, y, (ICON_SIZE - 4) as f32, (ICON_SIZE - 4) as f32, cg.rewardShader[0]);
            x += ICON_SIZE as f32;
        }
    }
    trap_R_SetColor(null());
}

/*
===============================================================================

LAGOMETER

===============================================================================
*/

const LAG_SAMPLES: c_int = 128;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct lagometer_t {
    pub frameSamples: [c_int; LAG_SAMPLES as usize],
    pub frameCount: c_int,
    pub snapshotFlags: [c_int; LAG_SAMPLES as usize],
    pub snapshotSamples: [c_int; LAG_SAMPLES as usize],
    pub snapshotCount: c_int,
}

#[no_mangle]
pub static mut lagometer: lagometer_t = unsafe { std::mem::zeroed() };

/// CG_AddLagometerFrameInfo: adds the current interpolate / extrapolate
/// bar for this frame
#[no_mangle]
pub unsafe extern "C" fn CG_AddLagometerFrameInfo() {
    let offset = cg.time.wrapping_sub(cg.latestSnapshotTime);
    lagometer.frameSamples[(lagometer.frameCount & (LAG_SAMPLES - 1)) as usize] = offset;
    lagometer.frameCount = lagometer.frameCount.wrapping_add(1);
}

/// CG_AddLagometerSnapshotInfo: each time a snapshot is received, log its
/// ping time and the number of snapshots that were dropped before it.
///
/// Pass NULL for a dropped packet.
#[no_mangle]
pub unsafe extern "C" fn CG_AddLagometerSnapshotInfo(snap: *mut snapshot_t) {
    let k = (lagometer.snapshotCount & (LAG_SAMPLES - 1)) as usize;
    // dropped packet
    if snap.is_null() {
        lagometer.snapshotSamples[k] = -1;
        lagometer.snapshotCount = lagometer.snapshotCount.wrapping_add(1);
        return;
    }

    // add this snapshot's info
    lagometer.snapshotSamples[k] = (*snap).ping;
    lagometer.snapshotFlags[k] = (*snap).snapFlags;
    lagometer.snapshotCount = lagometer.snapshotCount.wrapping_add(1);
}

/// CG_DrawDisconnect: should we draw something differnet for long lag vs
/// no packets?
unsafe fn CG_DrawDisconnect() {
    let mut cmd: usercmd_t = std::mem::zeroed();

    // draw the phone jack if we are completely past our buffers
    let cmdNum = trap_GetCurrentCmdNumber().wrapping_sub(CMD_BACKUP as c_int).wrapping_add(1);
    trap_GetUserCmd(cmdNum, &mut cmd);
    if cmd.serverTime <= (*cg.snap).ps.commandTime || cmd.serverTime > cg.time {
        // special check for map_restart // bk 0102165 - FIXME
        return;
    }

    // also add text in center of screen
    let s = c!("Connection Interrupted"); // bk 010215 - FIXME
    let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;
    CG_DrawBigString(320 - w / 2, 100, s, 1.0);

    // blink the icon
    if (cg.time >> 9) & 1 != 0 {
        return;
    }

    let x: f32 = (640 - 48) as f32;
    let y: f32 = (480 - 48) as f32;

    CG_DrawPic(x, y, 48.0, 48.0, trap_R_RegisterShader(c!("gfx/2d/net.tga")));
}

const MAX_LAGOMETER_PING: c_int = 900;
const MAX_LAGOMETER_RANGE: c_int = 300;

unsafe fn color_of(c: u8) -> *const f32 {
    g_color_table[ColorIndex(c as c_int) as usize].as_ptr()
}

/// CG_DrawLagometer
unsafe fn CG_DrawLagometer() {
    if cg_lagometer.integer == 0 || cgs.localServer != 0 {
        CG_DrawDisconnect();
        return;
    }

    //
    // draw the graph
    //
    let x: c_int = 640 - 48;
    let y: c_int = mp_else!(480 - 144, 480 - 48);

    trap_R_SetColor(null());
    CG_DrawPic(x as f32, y as f32, 48.0, 48.0, cgs.media.lagometerShader);

    let mut ax = x as f32;
    let mut ay = y as f32;
    let mut aw: f32 = 48.0;
    let mut ah: f32 = 48.0;
    CG_AdjustFrom640(&mut ax, &mut ay, &mut aw, &mut ah);

    let mut color = -1;
    let mut range = ah / 3.0;
    let mid = ay + range;

    let mut vscale = range / MAX_LAGOMETER_RANGE as f32;

    // draw the frame interpoalte / extrapolate graph
    let mut a: c_int = 0;
    while (a as f32) < aw {
        let i = (lagometer.frameCount.wrapping_sub(1).wrapping_sub(a) & (LAG_SAMPLES - 1)) as usize;
        let mut v = lagometer.frameSamples[i] as f32;
        v *= vscale;
        if v > 0.0 {
            if color != 1 {
                color = 1;
                trap_R_SetColor(color_of(COLOR_YELLOW));
            }
            if v > range {
                v = range;
            }
            trap_R_DrawStretchPic(ax + aw - a as f32, mid - v, 1.0, v, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
        } else if v < 0.0 {
            if color != 2 {
                color = 2;
                trap_R_SetColor(color_of(COLOR_BLUE));
            }
            v = -v;
            if v > range {
                v = range;
            }
            trap_R_DrawStretchPic(ax + aw - a as f32, mid, 1.0, v, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
        }
        a += 1;
    }

    // draw the snapshot latency / drop graph
    range = ah / 2.0;
    vscale = range / MAX_LAGOMETER_PING as f32;

    let mut a: c_int = 0;
    while (a as f32) < aw {
        let i = (lagometer.snapshotCount.wrapping_sub(1).wrapping_sub(a) & (LAG_SAMPLES - 1)) as usize;
        let mut v = lagometer.snapshotSamples[i] as f32;
        if v > 0.0 {
            if lagometer.snapshotFlags[i] & SNAPFLAG_RATE_DELAYED as c_int != 0 {
                if color != 5 {
                    color = 5; // YELLOW for rate delay
                    trap_R_SetColor(color_of(COLOR_YELLOW));
                }
            } else {
                if color != 3 {
                    color = 3;
                    trap_R_SetColor(color_of(COLOR_GREEN));
                }
            }
            v = v * vscale;
            if v > range {
                v = range;
            }
            trap_R_DrawStretchPic(ax + aw - a as f32, ay + ah - v, 1.0, v, 0.0, 0.0, 0.0, 0.0, cgs.media.whiteShader);
        } else if v < 0.0 {
            if color != 4 {
                color = 4; // RED for dropped snapshots
                trap_R_SetColor(color_of(COLOR_RED));
            }
            trap_R_DrawStretchPic(
                ax + aw - a as f32,
                ay + ah - range,
                1.0,
                range,
                0.0,
                0.0,
                0.0,
                0.0,
                cgs.media.whiteShader,
            );
        }
        a += 1;
    }

    trap_R_SetColor(null());

    if cg_nopredict.integer != 0 || cg_synchronousClients.integer != 0 {
        CG_DrawBigString(c_ftoi(ax), c_ftoi(ay), c!("snc"), 1.0);
    }

    CG_DrawDisconnect();
}

/*
===============================================================================

CENTER PRINTING

===============================================================================
*/

/// `SCREEN_HEIGHT * 0.30`, the y that every CG_CenterPrint call but
/// "FIGHT!" passes, as 1.32's cgame.qvm passes it: q3lcc folded the
/// constant to 143 (`CONST 143` before each such call in baseq3's and Team
/// Arena's cgame.qvm), where C's double arithmetic gives 144 and draws the
/// text a pixel lower. The module emulates the QVM.
pub const CENTERPRINT_Y: c_int = 143;

/// CG_CenterPrint: called for important messages that should stay in the
/// center of the screen for a few moments
#[no_mangle]
pub unsafe extern "C" fn CG_CenterPrint(str_: *const c_char, y: c_int, charWidth: c_int) {
    Q_strncpyz(cg.centerPrint.as_mut_ptr(), str_, cg.centerPrint.len() as c_int);

    cg.centerPrintTime = cg.time;
    cg.centerPrintY = y;
    cg.centerPrintCharWidth = charWidth;

    // count the number of lines for centering
    cg.centerPrintLines = 1;
    let mut s = cg.centerPrint.as_ptr();
    while *s != 0 {
        if *s == b'\n' as c_char {
            cg.centerPrintLines += 1;
        }
        s = s.add(1);
    }
}

/// CG_DrawCenterString
unsafe fn CG_DrawCenterString() {
    if cg.centerPrintTime == 0 {
        return;
    }

    let color = CG_FadeColor(cg.centerPrintTime, c_ftoi(1000.0 * cg_centertime.value));
    if color.is_null() {
        return;
    }

    trap_R_SetColor(color);

    let mut start = cg.centerPrint.as_ptr();

    let mut y = cg.centerPrintY - cg.centerPrintLines * BIGCHAR_HEIGHT as c_int / 2;

    loop {
        let mut linebuffer = [0 as c_char; 1024];

        let mut l = 0usize;
        while l < 50 {
            if *start.add(l) == 0 || *start.add(l) == b'\n' as c_char {
                break;
            }
            linebuffer[l] = *start.add(l);
            l += 1;
        }
        linebuffer[l] = 0;

        #[cfg(missionpack)]
        {
            let w = CG_Text_Width(linebuffer.as_ptr(), 0.5, 0);
            let h = CG_Text_Height(linebuffer.as_ptr(), 0.5, 0);
            let x = (SCREEN_WIDTH as c_int - w) / 2;
            CG_Text_Paint(
                x as f32,
                (y + h) as f32,
                0.5,
                color,
                linebuffer.as_ptr(),
                0.0,
                0,
                ITEM_TEXTSTYLE_SHADOWEDMORE as c_int,
            );
            y += h + 6;
        }
        #[cfg(not(missionpack))]
        {
            let w = cg.centerPrintCharWidth * CG_DrawStrlen(linebuffer.as_ptr());

            let x = (SCREEN_WIDTH as c_int - w) / 2;

            CG_DrawStringExt(
                x,
                y,
                linebuffer.as_ptr(),
                color,
                qfalse,
                qtrue,
                cg.centerPrintCharWidth,
                c_dtoi(cg.centerPrintCharWidth as f64 * 1.5),
                0,
            );

            y = c_dtoi(y as f64 + cg.centerPrintCharWidth as f64 * 1.5);
        }
        while *start != 0 && *start != b'\n' as c_char {
            start = start.add(1);
        }
        if *start == 0 {
            break;
        }
        start = start.add(1);
    }

    trap_R_SetColor(null());
}

/*
================================================================================

CROSSHAIR

================================================================================
*/

/// CG_DrawCrosshair
unsafe fn CG_DrawCrosshair() {
    if cg_drawCrosshair.integer == 0 {
        return;
    }

    if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int {
        return;
    }

    if cg.renderingThirdPerson != 0 {
        return;
    }

    // set color based on health
    if cg_crosshairHealth.integer != 0 {
        let mut hcolor: vec4_t = [0.0; 4];

        CG_ColorForHealth(hcolor.as_mut_ptr());
        trap_R_SetColor(hcolor.as_ptr());
    } else {
        trap_R_SetColor(null());
    }

    let mut w = cg_crosshairSize.value;
    let mut h = w;

    // pulse the size of the crosshair when picking up items
    let mut f = cg.time.wrapping_sub(cg.itemPickupBlendTime) as f32;
    if f > 0.0 && f < ITEM_BLOB_TIME as f32 {
        f /= ITEM_BLOB_TIME as f32;
        w *= 1.0 + f;
        h *= 1.0 + f;
    }

    let mut x = cg_crosshairX.integer as f32;
    let mut y = cg_crosshairY.integer as f32;
    CG_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    let mut ca = cg_drawCrosshair.integer;
    if ca < 0 {
        ca = 0;
    }
    let hShader = cgs.media.crosshairShader[(ca % NUM_CROSSHAIRS as c_int) as usize];

    trap_R_DrawStretchPic(
        ((x + cg.refdef.x as f32) as f64 + 0.5 * (cg.refdef.width as f32 - w) as f64) as f32,
        ((y + cg.refdef.y as f32) as f64 + 0.5 * (cg.refdef.height as f32 - h) as f64) as f32,
        w,
        h,
        0.0,
        0.0,
        1.0,
        1.0,
        hShader,
    );
}

/// CG_ScanForCrosshairEntity
unsafe fn CG_ScanForCrosshairEntity() {
    let mut trace: trace_t = zeroed();
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];

    VectorCopy(cg.refdef.vieworg.as_ptr(), start.as_mut_ptr());
    VectorMA(start.as_ptr(), 131072.0, cg.refdef.viewaxis[0].as_ptr(), end.as_mut_ptr());

    CG_Trace(
        &mut trace,
        start.as_ptr(),
        vec3_origin.as_ptr(),
        vec3_origin.as_ptr(),
        end.as_ptr(),
        (*cg.snap).ps.clientNum,
        (CONTENTS_SOLID | CONTENTS_BODY) as c_int,
    );
    if trace.entityNum >= MAX_CLIENTS as c_int {
        return;
    }

    // if the player is in fog, don't show it
    let content = trap_CM_PointContents(trace.endpos.as_ptr(), 0);
    if content & CONTENTS_FOG as c_int != 0 {
        return;
    }

    // if the player is invisible, don't show it
    if cg_entities[trace.entityNum as usize].currentState.powerups & (1 << PW_INVIS as c_int) != 0 {
        return;
    }

    // update the fade timer
    cg.crosshairClientNum = trace.entityNum;
    cg.crosshairClientTime = cg.time;
}

/// CG_DrawCrosshairNames
unsafe fn CG_DrawCrosshairNames() {
    if cg_drawCrosshair.integer == 0 {
        return;
    }
    if cg_drawCrosshairNames.integer == 0 {
        return;
    }
    if cg.renderingThirdPerson != 0 {
        return;
    }

    // scan the known entities to see if the crosshair is sighted on one
    CG_ScanForCrosshairEntity();

    // draw the name of the player being looked at
    let color = CG_FadeColor(cg.crosshairClientTime, 1000);
    if color.is_null() {
        trap_R_SetColor(null());
        return;
    }

    let name = cgs.clientinfo[cg.crosshairClientNum as usize].name.as_ptr();
    #[cfg(missionpack)]
    {
        *color.add(3) *= 0.5;
        let w = CG_Text_Width(name, 0.3, 0) as f32;
        CG_Text_Paint(320.0 - w / 2.0, 190.0, 0.3, color, name, 0.0, 0, ITEM_TEXTSTYLE_SHADOWED as c_int);
    }
    #[cfg(not(missionpack))]
    {
        let w = (CG_DrawStrlen(name) * BIGCHAR_WIDTH as c_int) as f32;
        CG_DrawBigString(c_ftoi(320.0 - w / 2.0), 170, name, *color.add(3) * 0.5);
    }
    trap_R_SetColor(null());
}

//==============================================================================

/// CG_DrawSpectator
unsafe fn CG_DrawSpectator() {
    CG_DrawBigString(320 - 9 * 8, 440, c!("SPECTATOR"), 1.0);
    if cgs.gametype == GT_TOURNAMENT {
        CG_DrawBigString(320 - 15 * 8, 460, c!("waiting to play"), 1.0);
    } else if cgs.gametype >= GT_TEAM {
        CG_DrawBigString(320 - 39 * 8, 460, c!("press ESC and use the JOIN menu to play"), 1.0);
    }
}

/// CG_DrawVote
unsafe fn CG_DrawVote() {
    if cgs.voteTime == 0 {
        return;
    }

    // play a talk beep whenever it is modified
    if cgs.voteModified != 0 {
        cgs.voteModified = qfalse;
        trap_S_StartLocalSound(cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
    }

    let mut sec = (VOTE_TIME as c_int).wrapping_sub(cg.time.wrapping_sub(cgs.voteTime)) / 1000;
    if sec < 0 {
        sec = 0;
    }
    let s = va(
        c!("VOTE(%i):%s yes:%i no:%i"),
        sec,
        cgs.voteString.as_ptr(),
        cgs.voteYes,
        cgs.voteNo,
    );
    CG_DrawSmallString(0, 58, s, 1.0);
    #[cfg(missionpack)]
    {
        let s = c!("or press ESC then click Vote");
        CG_DrawSmallString(0, 58 + SMALLCHAR_HEIGHT as c_int + 2, s, 1.0);
    }
}

/// CG_DrawTeamVote
unsafe fn CG_DrawTeamVote() {
    let cs_offset: usize;
    if (*cgs.clientinfo.as_ptr()).team == TEAM_RED {
        cs_offset = 0;
    } else if (*cgs.clientinfo.as_ptr()).team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }

    if cgs.teamVoteTime[cs_offset] == 0 {
        return;
    }

    // play a talk beep whenever it is modified
    if cgs.teamVoteModified[cs_offset] != 0 {
        cgs.teamVoteModified[cs_offset] = qfalse;
        trap_S_StartLocalSound(cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
    }

    let mut sec = (VOTE_TIME as c_int).wrapping_sub(cg.time.wrapping_sub(cgs.teamVoteTime[cs_offset])) / 1000;
    if sec < 0 {
        sec = 0;
    }
    let s = va(
        c!("TEAMVOTE(%i):%s yes:%i no:%i"),
        sec,
        cgs.teamVoteString[cs_offset].as_ptr(),
        cgs.teamVoteYes[cs_offset],
        cgs.teamVoteNo[cs_offset],
    );
    CG_DrawSmallString(0, 90, s, 1.0);
}

#[cfg(missionpack)]
#[used]
static mut firstTime: qboolean = qtrue;

/// CG_DrawScoreboard
unsafe fn CG_DrawScoreboard() -> qboolean {
    #[cfg(missionpack)]
    {
        if !menuScoreboard.is_null() {
            (*menuScoreboard).window.flags &= !(WINDOW_FORCED as c_int);
        }
        if cg_paused.integer != 0 {
            cg.deferredPlayerLoading = 0;
            firstTime = qtrue;
            return qfalse;
        }

        // should never happen in Team Arena
        if cgs.gametype == GT_SINGLE_PLAYER && cg.predictedPlayerState.pm_type == PM_INTERMISSION as c_int {
            cg.deferredPlayerLoading = 0;
            firstTime = qtrue;
            return qfalse;
        }

        // don't draw scoreboard during death while warmup up
        if cg.warmup != 0 && cg.showScores == 0 {
            return qfalse;
        }

        if cg.showScores != 0
            || cg.predictedPlayerState.pm_type == PM_DEAD as c_int
            || cg.predictedPlayerState.pm_type == PM_INTERMISSION as c_int
        {
            // fade = 1.0, unused
        } else {
            let fadeColor = CG_FadeColor(cg.scoreFadeTime, FADE_TIME as c_int);
            if fadeColor.is_null() {
                // next time scoreboard comes up, don't print killer
                cg.deferredPlayerLoading = 0;
                cg.killerName[0] = 0;
                firstTime = qtrue;
                return qfalse;
            }
        }

        if menuScoreboard.is_null() {
            if cgs.gametype >= GT_TEAM {
                menuScoreboard = Menus_FindByName(c!("teamscore_menu"));
            } else {
                menuScoreboard = Menus_FindByName(c!("score_menu"));
            }
        }

        if !menuScoreboard.is_null() {
            if firstTime != 0 {
                CG_SetScoreSelection(menuScoreboard as *mut c_void);
                firstTime = qfalse;
            }
            Menu_Paint(menuScoreboard, qtrue);
        }

        // load any models that have been deferred
        cg.deferredPlayerLoading = cg.deferredPlayerLoading.wrapping_add(1);
        if cg.deferredPlayerLoading > 10 {
            CG_LoadDeferredPlayers();
        }

        qtrue
    }
    #[cfg(not(missionpack))]
    {
        CG_DrawOldScoreboard()
    }
}

/// CG_DrawIntermission
unsafe fn CG_DrawIntermission() {
    #[cfg(not(missionpack))]
    if cgs.gametype == GT_SINGLE_PLAYER {
        CG_DrawCenterString();
        return;
    }
    cg.scoreFadeTime = cg.time;
    cg.scoreBoardShowing = CG_DrawScoreboard();
}

/// CG_DrawFollow
unsafe fn CG_DrawFollow() -> qboolean {
    if (*cg.snap).ps.pm_flags & PMF_FOLLOW as c_int == 0 {
        return qfalse;
    }
    let color: vec4_t = [1.0, 1.0, 1.0, 1.0];

    CG_DrawBigString(320 - 9 * 8, 24, c!("following"), 1.0);

    let name = cgs.clientinfo[(*cg.snap).ps.clientNum as usize].name.as_ptr();

    let x = (0.5 * (640 - GIANT_WIDTH as c_int * CG_DrawStrlen(name)) as f64) as f32;

    CG_DrawStringExt(c_ftoi(x), 40, name, color.as_ptr(), qtrue, qtrue, GIANT_WIDTH as c_int, GIANT_HEIGHT as c_int, 0);

    qtrue
}

/// CG_DrawAmmoWarning
unsafe fn CG_DrawAmmoWarning() {
    if cg_drawAmmoWarning.integer == 0 {
        return;
    }

    if cg.lowAmmoWarning == 0 {
        return;
    }

    let s = if cg.lowAmmoWarning == 2 { c!("OUT OF AMMO") } else { c!("LOW AMMO WARNING") };
    let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;
    CG_DrawBigString(320 - w / 2, 64, s, 1.0);
}

#[cfg(missionpack)]
#[used]
static mut proxTime: c_int = 0;
#[cfg(missionpack)]
#[used]
static mut proxCounter: c_int = 0;
#[cfg(missionpack)]
#[used]
static mut proxTick: c_int = 0;

/// CG_DrawProxWarning
#[cfg(missionpack)]
unsafe fn CG_DrawProxWarning() {
    let mut s = [0 as c_char; 32];

    if (*cg.snap).ps.eFlags & EF_TICKING as c_int == 0 {
        proxTime = 0;
        return;
    }

    if proxTime == 0 {
        proxTime = cg.time.wrapping_add(5000);
        proxCounter = 5;
        proxTick = 0;
    }

    if cg.time > proxTime {
        proxTick = proxCounter;
        proxCounter = proxCounter.wrapping_sub(1);
        proxTime = cg.time.wrapping_add(1000);
    }

    if proxTick != 0 {
        Com_sprintf(
            s.as_mut_ptr(),
            s.len() as c_int,
            c!("INTERNAL COMBUSTION IN: %i"),
            proxTick,
        );
    } else {
        Com_sprintf(s.as_mut_ptr(), s.len() as c_int, c!("YOU HAVE BEEN MINED"));
    }

    let w = CG_DrawStrlen(s.as_ptr()) * BIGCHAR_WIDTH as c_int;
    CG_DrawBigStringColor(
        320 - w / 2,
        64 + BIGCHAR_HEIGHT as c_int,
        s.as_ptr(),
        g_color_table[ColorIndex(COLOR_RED as c_int) as usize].as_mut_ptr(),
    );
}

/// CG_DrawWarmup
unsafe fn CG_DrawWarmup() {
    let mut sec = cg.warmup;
    if sec == 0 {
        return;
    }

    if sec < 0 {
        let s = c!("Waiting for players");
        let w = CG_DrawStrlen(s) * BIGCHAR_WIDTH as c_int;
        CG_DrawBigString(320 - w / 2, 24, s, 1.0);
        cg.warmupCount = 0;
        return;
    }

    if cgs.gametype == GT_TOURNAMENT {
        // find the two active players
        let mut ci1: *mut clientInfo_t = null_mut();
        let mut ci2: *mut clientInfo_t = null_mut();
        for i in 0..cgs.maxclients.max(0) as usize {
            if cgs.clientinfo[i].infoValid != 0 && cgs.clientinfo[i].team == TEAM_FREE {
                if ci1.is_null() {
                    ci1 = addr_of_mut!(cgs.clientinfo[i]);
                } else {
                    ci2 = addr_of_mut!(cgs.clientinfo[i]);
                }
            }
        }

        if !ci1.is_null() && !ci2.is_null() {
            let s = va(c!("%s vs %s"), (*ci1).name.as_ptr(), (*ci2).name.as_ptr());
            #[cfg(missionpack)]
            {
                let w = CG_Text_Width(s, 0.6, 0);
                CG_Text_Paint(
                    (320 - w / 2) as f32,
                    60.0,
                    0.6,
                    colorWhite.as_mut_ptr(),
                    s,
                    0.0,
                    0,
                    ITEM_TEXTSTYLE_SHADOWEDMORE as c_int,
                );
            }
            #[cfg(not(missionpack))]
            {
                let w = CG_DrawStrlen(s);
                let cw = if w > 640 / GIANT_WIDTH as c_int { 640 / w } else { GIANT_WIDTH as c_int };
                CG_DrawStringExt(
                    320 - w * cw / 2,
                    20,
                    s,
                    colorWhite.as_ptr(),
                    qfalse,
                    qtrue,
                    cw,
                    c_ftoi(cw as f32 * 1.5),
                    0,
                );
            }
        }
    } else {
        let s = if cgs.gametype == GT_FFA {
            c!("Free For All")
        } else if cgs.gametype == GT_TEAM {
            c!("Team Deathmatch")
        } else if cgs.gametype == GT_CTF {
            c!("Capture the Flag")
        } else if cfg!(missionpack) && cgs.gametype == GT_1FCTF {
            c!("One Flag CTF")
        } else if cfg!(missionpack) && cgs.gametype == GT_OBELISK {
            c!("Overload")
        } else if cfg!(missionpack) && cgs.gametype == GT_HARVESTER {
            c!("Harvester")
        } else {
            c!("")
        };
        #[cfg(missionpack)]
        {
            let w = CG_Text_Width(s, 0.6, 0);
            CG_Text_Paint(
                (320 - w / 2) as f32,
                90.0,
                0.6,
                colorWhite.as_mut_ptr(),
                s,
                0.0,
                0,
                ITEM_TEXTSTYLE_SHADOWEDMORE as c_int,
            );
        }
        #[cfg(not(missionpack))]
        {
            let w = CG_DrawStrlen(s);
            let cw = if w > 640 / GIANT_WIDTH as c_int { 640 / w } else { GIANT_WIDTH as c_int };
            CG_DrawStringExt(
                320 - w * cw / 2,
                25,
                s,
                colorWhite.as_ptr(),
                qfalse,
                qtrue,
                cw,
                c_ftoi(cw as f32 * 1.1),
                0,
            );
        }
    }

    sec = sec.wrapping_sub(cg.time) / 1000;
    if sec < 0 {
        cg.warmup = 0;
        sec = 0;
    }
    let s = va(c!("Starts in: %i"), sec + 1);
    if sec != cg.warmupCount {
        cg.warmupCount = sec;
        match sec {
            0 => trap_S_StartLocalSound(cgs.media.count1Sound, CHAN_ANNOUNCER as c_int),
            1 => trap_S_StartLocalSound(cgs.media.count2Sound, CHAN_ANNOUNCER as c_int),
            2 => trap_S_StartLocalSound(cgs.media.count3Sound, CHAN_ANNOUNCER as c_int),
            _ => {}
        }
    }
    let (cw, scale): (c_int, f32) = match cg.warmupCount {
        0 => (28, 0.54),
        1 => (24, 0.51),
        2 => (20, 0.48),
        _ => (16, 0.45),
    };

    #[cfg(missionpack)]
    {
        let _ = cw;
        let w = CG_Text_Width(s, scale, 0);
        CG_Text_Paint(
            (320 - w / 2) as f32,
            125.0,
            scale,
            colorWhite.as_mut_ptr(),
            s,
            0.0,
            0,
            ITEM_TEXTSTYLE_SHADOWEDMORE as c_int,
        );
    }
    #[cfg(not(missionpack))]
    {
        let _ = scale;
        let w = CG_DrawStrlen(s);
        CG_DrawStringExt(320 - w * cw / 2, 70, s, colorWhite.as_ptr(), qfalse, qtrue, cw, c_dtoi(cw as f64 * 1.5), 0);
    }
}

//==================================================================================

/// CG_DrawTimedMenus
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn CG_DrawTimedMenus() {
    if cg.voiceTime != 0 {
        let t = cg.time.wrapping_sub(cg.voiceTime);
        if t > 2500 {
            Menus_CloseByName(c!("voiceMenu"));
            trap_Cvar_Set(c!("cl_conXOffset"), c!("0"));
            cg.voiceTime = 0;
        }
    }
}

/// CG_Draw2D
unsafe fn CG_Draw2D() {
    #[cfg(missionpack)]
    if cgs.orderPending != 0 && cg.time > cgs.orderTime {
        CG_CheckOrderPending();
    }
    // if we are taking a levelshot for the menu, don't draw anything
    if cg.levelShot != 0 {
        return;
    }

    if cg_draw2D.integer == 0 {
        return;
    }

    if (*cg.snap).ps.pm_type == PM_INTERMISSION as c_int {
        CG_DrawIntermission();
        return;
    }

    if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int {
        CG_DrawSpectator();
        CG_DrawCrosshair();
        CG_DrawCrosshairNames();
    } else {
        // don't draw any status if dead or the scoreboard is being explicitly shown
        if cg.showScores == 0 && (*cg.snap).ps.stats[STAT_HEALTH as usize] > 0 {
            #[cfg(missionpack)]
            if cg_drawStatus.integer != 0 {
                Menu_PaintAll();
                CG_DrawTimedMenus();
            }
            #[cfg(not(missionpack))]
            CG_DrawStatusBar();

            CG_DrawAmmoWarning();

            #[cfg(missionpack)]
            CG_DrawProxWarning();
            CG_DrawCrosshair();
            CG_DrawCrosshairNames();
            CG_DrawWeaponSelect();

            #[cfg(not(missionpack))]
            CG_DrawHoldableItem();
            CG_DrawReward();
        }

        if cgs.gametype >= GT_TEAM {
            #[cfg(not(missionpack))]
            CG_DrawTeamInfo();
        }
    }

    CG_DrawVote();
    CG_DrawTeamVote();

    CG_DrawLagometer();

    #[cfg(missionpack)]
    if cg_paused.integer == 0 {
        CG_DrawUpperRight();
    }
    #[cfg(not(missionpack))]
    CG_DrawUpperRight();

    #[cfg(not(missionpack))]
    {
        CG_DrawLowerRight();
        CG_DrawLowerLeft();
    }

    if CG_DrawFollow() == 0 {
        CG_DrawWarmup();
    }

    // don't draw center string if scoreboard is up
    cg.scoreBoardShowing = CG_DrawScoreboard();
    if cg.scoreBoardShowing == 0 {
        CG_DrawCenterString();
    }
}

/// CG_DrawTourneyScoreboard
unsafe fn CG_DrawTourneyScoreboard() {
    #[cfg(not(missionpack))]
    CG_DrawOldTourneyScoreboard();
}

/// CG_DrawActive: perform all drawing needed to completely fill the screen
#[no_mangle]
pub unsafe extern "C" fn CG_DrawActive(stereoView: stereoFrame_t) {
    // optionally draw the info screen instead
    if cg.snap.is_null() {
        CG_DrawInformation();
        return;
    }

    // optionally draw the tournement scoreboard instead
    if (*cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_SPECTATOR as c_int
        && ((*cg.snap).ps.pm_flags & PMF_SCOREBOARD as c_int) != 0
    {
        CG_DrawTourneyScoreboard();
        return;
    }

    let separation: f32 = match stereoView {
        STEREO_CENTER => 0.0,
        STEREO_LEFT => -cg_stereoSeparation.value / 2.0,
        STEREO_RIGHT => cg_stereoSeparation.value / 2.0,
        _ => {
            CG_Error(c!("CG_DrawActive: Undefined stereoView"));
            0.0
        }
    };

    // clear around the rendered view if sized down
    CG_TileClear();

    // offset vieworg appropriately if we're doing stereo separation
    let mut baseOrg: vec3_t = [0.0; 3];
    VectorCopy(cg.refdef.vieworg.as_ptr(), baseOrg.as_mut_ptr());
    if separation != 0.0 {
        let vieworg = addr_of_mut!(cg.refdef.vieworg) as *mut vec_t;
        VectorMA(vieworg, -separation, cg.refdef.viewaxis[1].as_ptr(), vieworg);
    }

    // draw 3D view
    trap_R_RenderScene(addr_of!(cg.refdef));

    // restore original viewpoint if running stereo
    if separation != 0.0 {
        VectorCopy(baseOrg.as_ptr(), cg.refdef.vieworg.as_mut_ptr());
    }

    // draw status bar and other floating elements
    CG_Draw2D();
}
