//! cg_newdraw.c: the missionpack HUD's owner-draws (the menu items of the
//! hud menus whose drawing is done by the cgame: health, armor, ammo,
//! heads, flags, the selected team mate, team chat, medals, the scrolling
//! spectator list, ...), the team-order selection (CG_SelectNextPlayer,
//! CG_CheckOrderPending), and the cgame's mouse and key handling through
//! the ui_shared.c Display_* functions. Compiled only in missionpack.
//!
//! Found in the C:
//! - CG_SetPrintString strcpys its argument into the 256-byte chat lines
//!   with no bound; the copy here stops at the buffer's end (nothing calls
//!   it, so no string reaches it today).
//! - CG_Text_Paint_Limit indexes the font's glyph table with a signed char:
//!   a byte from 0x80 up gives a negative index, up to 128 glyphs (10 KB)
//!   before the table, read only when the character is drawn. The port
//!   reads the same memory through a raw pointer, as the C does.
//! - CG_CheckOrderPending indexes sortedTeamPlayers with
//!   cg_currentSelectedPlayer, unchecked (a cvar the player can set), as do
//!   the selected-player draws with cgs.currentVoiceClient and a client's
//!   curWeapon, and CG_DrawMedal with cg.selectedScore: those reads go
//!   through raw pointers, as in the C.
//! - CG_CheckOrderPending sends "cmd vsay_team %s" with a NULL p2 when the
//!   current order is none of the known tasks; glibc prints "(null)", and
//!   the port passes the same NULL to the same format.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

// set in CG_ParseTeamInfo

//static char systemChat[256];
//static char teamChat1[256];
//static char teamChat2[256];

/// `cgs.clientinfo + n`, unchecked as in the C
unsafe fn clientinfo(mut cx: Cx, n: c_int) -> *mut clientInfo_t {
    (addr_of_mut!(cx.cgs.clientinfo) as *mut clientInfo_t).wrapping_offset(n as isize)
}

/// `sortedTeamPlayers[n]`, unchecked as in the C
unsafe fn sortedTeamPlayer(cx: Cx, n: c_int) -> c_int {
    *(addr_of!(cx.sortedTeamPlayers) as *const c_int).wrapping_offset(n as isize)
}

/// `&cg_weapons[n]`, unchecked as in the C
unsafe fn weaponInfo(mut cx: Cx, n: c_int) -> *mut weaponInfo_t {
    (addr_of_mut!(cx.cg_weapons) as *mut weaponInfo_t).wrapping_offset(n as isize)
}

/// `&cg_items[n]`, unchecked as in the C
unsafe fn itemInfo(mut cx: Cx, n: c_int) -> *mut itemInfo_t {
    (addr_of_mut!(cx.cg_items) as *mut itemInfo_t).wrapping_offset(n as isize)
}

/// `&cg_entities[n]`, unchecked as in the C
unsafe fn centity(mut cx: Cx, n: c_int) -> *mut centity_t {
    (addr_of_mut!(cx.cg_entities) as *mut centity_t).wrapping_offset(n as isize)
}

pub unsafe extern "C-unwind" fn CG_InitTeamChat(mut cx: Cx) {
    cx.teamChat1 = [0; 256];
    cx.teamChat2 = [0; 256];
    cx.systemChat = [0; 256];
}

pub unsafe extern "C-unwind" fn CG_CheckOrderPending(mut cx: Cx) {
    if cx.cgs.gametype < GT_CTF {
        return;
    }
    if cx.cgs.orderPending != 0 {
        //clientInfo_t *ci = cgs.clientinfo + sortedTeamPlayers[cg_currentSelectedPlayer.integer];
        let mut p1: *const c_char = null();
        let mut p2: *const c_char = null();
        let mut b: *const c_char = null();
        match cx.cgs.currentOrder {
            TEAMTASK_OFFENSE => {
                p1 = VOICECHAT_ONOFFENSE.as_ptr() as *const c_char;
                p2 = VOICECHAT_OFFENSE.as_ptr() as *const c_char;
                b = c!("+button7; wait; -button7");
            }
            TEAMTASK_DEFENSE => {
                p1 = VOICECHAT_ONDEFENSE.as_ptr() as *const c_char;
                p2 = VOICECHAT_DEFEND.as_ptr() as *const c_char;
                b = c!("+button8; wait; -button8");
            }
            TEAMTASK_PATROL => {
                p1 = VOICECHAT_ONPATROL.as_ptr() as *const c_char;
                p2 = VOICECHAT_PATROL.as_ptr() as *const c_char;
                b = c!("+button9; wait; -button9");
            }
            TEAMTASK_FOLLOW => {
                p1 = VOICECHAT_ONFOLLOW.as_ptr() as *const c_char;
                p2 = VOICECHAT_FOLLOWME.as_ptr() as *const c_char;
                b = c!("+button10; wait; -button10");
            }
            TEAMTASK_CAMP => {
                p1 = VOICECHAT_ONCAMPING.as_ptr() as *const c_char;
                p2 = VOICECHAT_CAMP.as_ptr() as *const c_char;
            }
            TEAMTASK_RETRIEVE => {
                p1 = VOICECHAT_ONGETFLAG.as_ptr() as *const c_char;
                p2 = VOICECHAT_RETURNFLAG.as_ptr() as *const c_char;
            }
            TEAMTASK_ESCORT => {
                p1 = VOICECHAT_ONFOLLOWCARRIER.as_ptr() as *const c_char;
                p2 = VOICECHAT_FOLLOWFLAGCARRIER.as_ptr() as *const c_char;
            }
            _ => {}
        }

        if cx.cv.cg_currentSelectedPlayer.integer == cx.numSortedTeamPlayers {
            // to everyone
            // (p2 may be NULL here: glibc prints "(null)", see the module doc)
            trap_SendConsoleCommand(cstr(va!(c!("cmd vsay_team %s\n"), p2)));
        } else {
            // for the player self
            if sortedTeamPlayer(cx, cx.cv.cg_currentSelectedPlayer.integer) == (*cx.cg.snap).ps.clientNum
                && !p1.is_null()
            {
                trap_SendConsoleCommand(cstr(va!(c!("teamtask %i\n"), cx.cgs.currentOrder)));
                //trap_SendConsoleCommand(va("cmd say_team %s\n", p2));
                trap_SendConsoleCommand(cstr(va!(c!("cmd vsay_team %s\n"), p1)));
            } else if !p2.is_null() {
                //trap_SendConsoleCommand(va("cmd say_team %s, %s\n", ci->name,p));
                trap_SendConsoleCommand(cstr(va!(
                    c!("cmd vtell %d %s\n"),
                    sortedTeamPlayer(cx, cx.cv.cg_currentSelectedPlayer.integer),
                    p2,
                )));
            }
        }
        if !b.is_null() {
            trap_SendConsoleCommand(cstr(b));
        }
        cx.cgs.orderPending = qfalse;
    }
}

unsafe fn CG_SetSelectedPlayerName(mut cx: Cx) {
    if cx.cv.cg_currentSelectedPlayer.integer >= 0 && cx.cv.cg_currentSelectedPlayer.integer < cx.numSortedTeamPlayers {
        let ci = clientinfo(cx, sortedTeamPlayer(cx, cx.cv.cg_currentSelectedPlayer.integer));
        if !ci.is_null() {
            trap_Cvar_Set(c"cg_selectedPlayerName", cstr((*ci).name.as_ptr()));
            trap_Cvar_Set(
                c"cg_selectedPlayer",
                cstr(va!(c!("%d"), sortedTeamPlayer(cx, cx.cv.cg_currentSelectedPlayer.integer))),
            );
            cx.cgs.currentOrder = (*ci).teamTask;
        }
    } else {
        trap_Cvar_Set(c"cg_selectedPlayerName", c"Everyone");
    }
}

pub unsafe extern "C-unwind" fn CG_GetSelectedPlayer(mut cx: Cx) -> c_int {
    if cx.cv.cg_currentSelectedPlayer.integer < 0 || cx.cv.cg_currentSelectedPlayer.integer >= cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = 0;
    }
    cx.cv.cg_currentSelectedPlayer.integer
}

pub unsafe extern "C-unwind" fn CG_SelectNextPlayer(mut cx: Cx) {
    CG_CheckOrderPending(cx);
    if cx.cv.cg_currentSelectedPlayer.integer >= 0 && cx.cv.cg_currentSelectedPlayer.integer < cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = cx.cv.cg_currentSelectedPlayer.integer.wrapping_add(1);
    } else {
        cx.cv.cg_currentSelectedPlayer.integer = 0;
    }
    CG_SetSelectedPlayerName(cx);
}

pub unsafe extern "C-unwind" fn CG_SelectPrevPlayer(mut cx: Cx) {
    CG_CheckOrderPending(cx);
    if cx.cv.cg_currentSelectedPlayer.integer > 0 && cx.cv.cg_currentSelectedPlayer.integer < cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = cx.cv.cg_currentSelectedPlayer.integer.wrapping_sub(1);
    } else {
        cx.cv.cg_currentSelectedPlayer.integer = cx.numSortedTeamPlayers;
    }
    CG_SetSelectedPlayerName(cx);
}

unsafe fn CG_DrawPlayerArmorIcon(mut cx: Cx, rect: *mut rectDef_t, draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    if cx.cv.cg_drawStatus.integer == 0 {
        return;
    }

    let _cent = centity(cx, (*cx.cg.snap).ps.clientNum);
    let _ps = addr_of_mut!((*cx.cg.snap).ps);

    if draw2D != 0 || (cx.cv.cg_draw3dIcons.integer == 0 && cx.cv.cg_drawIcons.integer != 0) {
        // bk001206 - parentheses
        CG_DrawPic(cx, (*rect).x, (*rect).y + (*rect).h / 2.0 + 1.0, (*rect).w, (*rect).h, cx.cgs.media.armorIcon);
    } else if cx.cv.cg_draw3dIcons.integer != 0 {
        VectorClear(angles.as_mut_ptr());
        origin[0] = 90.0;
        origin[1] = 0.0;
        origin[2] = -10.0;
        angles[YAW] = (((cx.cg.time & 2047) * 360) as f64 / 2048.0) as f32;

        CG_Draw3DModel(
            cx,
            (*rect).x,
            (*rect).y,
            (*rect).w,
            (*rect).h,
            cx.cgs.media.armorModel,
            0,
            origin.as_mut_ptr(),
            angles.as_mut_ptr(),
        );
    }
}

unsafe fn CG_DrawPlayerArmorValue(
    mut cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];

    let _cent = centity(cx, (*cx.cg.snap).ps.clientNum);
    let ps = addr_of_mut!((*cx.cg.snap).ps);

    let mut value = (*ps).stats[STAT_ARMOR as usize];

    if shader != 0 {
        trap_R_SetColor(vec4_opt(color));
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
        trap_R_SetColor(None);
    } else {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), value);
        value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
        CG_Text_Paint(
            cx,
            (*rect).x + ((*rect).w - value as f32) / 2.0,
            (*rect).y + (*rect).h,
            scale,
            color,
            num.as_ptr(),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn CG_DrawPlayerAmmoIcon(mut cx: Cx, rect: *mut rectDef_t, draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    let cent = centity(cx, (*cx.cg.snap).ps.clientNum);
    let _ps = addr_of_mut!((*cx.cg.snap).ps);

    if draw2D != 0 || (cx.cv.cg_draw3dIcons.integer == 0 && cx.cv.cg_drawIcons.integer != 0) {
        // bk001206 - parentheses
        let icon: qhandle_t = (*weaponInfo(cx, cx.cg.predictedPlayerState.weapon)).ammoIcon;
        if icon != 0 {
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, icon);
        }
    } else if cx.cv.cg_draw3dIcons.integer != 0 {
        if (*cent).currentState.weapon != 0 && (*weaponInfo(cx, (*cent).currentState.weapon)).ammoModel != 0 {
            VectorClear(angles.as_mut_ptr());
            origin[0] = 70.0;
            origin[1] = 0.0;
            origin[2] = 0.0;
            angles[YAW] = (90.0 + 20.0 * (cx.cg.time as f64 / 1000.0).sin()) as f32;
            CG_Draw3DModel(
                cx,
                (*rect).x,
                (*rect).y,
                (*rect).w,
                (*rect).h,
                (*weaponInfo(cx, (*cent).currentState.weapon)).ammoModel,
                0,
                origin.as_mut_ptr(),
                angles.as_mut_ptr(),
            );
        }
    }
}

unsafe fn CG_DrawPlayerAmmoValue(
    mut cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];

    let cent = centity(cx, (*cx.cg.snap).ps.clientNum);
    let ps = addr_of_mut!((*cx.cg.snap).ps);

    if (*cent).currentState.weapon != 0 {
        let mut value = *(addr_of!((*ps).ammo) as *const c_int).wrapping_offset((*cent).currentState.weapon as isize);
        if value > -1 {
            if shader != 0 {
                trap_R_SetColor(vec4_opt(color));
                CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
                trap_R_SetColor(None);
            } else {
                com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), value);
                value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
                CG_Text_Paint(
                    cx,
                    (*rect).x + ((*rect).w - value as f32) / 2.0,
                    (*rect).y + (*rect).h,
                    scale,
                    color,
                    num.as_ptr(),
                    0.0,
                    0,
                    textStyle,
                );
            }
        }
    }
}

unsafe fn CG_DrawPlayerHead(mut cx: Cx, rect: *mut rectDef_t, _draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let size: f32;
    let stretch: f32;
    let mut frac: f32;
    let mut x: f32 = (*rect).x;

    VectorClear(angles.as_mut_ptr());

    // in float, as 1.32's cgame.qvm computes it: see CG_DrawStatusBarHead
    if cx.cg.damageTime != 0.0 && (cx.cg.time as f32 - cx.cg.damageTime) < DAMAGE_TIME as f32 {
        frac = (cx.cg.time as f32 - cx.cg.damageTime) / DAMAGE_TIME as f32;
        size = (*rect).w * 1.25 * (1.5 - frac * 0.5);

        stretch = size - (*rect).w * 1.25;
        // kick in the direction of damage
        x -= stretch * 0.5 + cx.cg.damageX * stretch * 0.5;

        cx.cg.headStartYaw = 180.0 + cx.cg.damageX * 45.0;

        cx.cg.headEndYaw = 180.0 + 20.0 * cos_qvm(crandom_qvm() * M_PI as f32);
        cx.cg.headEndPitch = 5.0 * cos_qvm(crandom_qvm() * M_PI as f32);

        cx.cg.headStartTime = cx.cg.time;
        cx.cg.headEndTime = c_ftoi(cx.cg.time.wrapping_add(100) as f32 + random() * 2000.0);
    } else {
        if cx.cg.time >= cx.cg.headEndTime {
            // select a new head angle
            cx.cg.headStartYaw = cx.cg.headEndYaw;
            cx.cg.headStartPitch = cx.cg.headEndPitch;
            cx.cg.headStartTime = cx.cg.headEndTime;
            cx.cg.headEndTime = c_ftoi(cx.cg.time.wrapping_add(100) as f32 + random() * 2000.0);

            cx.cg.headEndYaw = 180.0 + 20.0 * cos_qvm(crandom_qvm() * M_PI as f32);
            cx.cg.headEndPitch = 5.0 * cos_qvm(crandom_qvm() * M_PI as f32);
        }

        size = (*rect).w * 1.25;
    }
    let _ = size;

    // if the server was frozen for a while we may have a bad head start time
    if cx.cg.headStartTime > cx.cg.time {
        cx.cg.headStartTime = cx.cg.time;
    }

    frac = cx.cg.time.wrapping_sub(cx.cg.headStartTime) as f32
        / cx.cg.headEndTime.wrapping_sub(cx.cg.headStartTime) as f32;
    frac = frac * frac * (3.0 - 2.0 * frac);
    angles[YAW] = cx.cg.headStartYaw + (cx.cg.headEndYaw - cx.cg.headStartYaw) * frac;
    angles[PITCH] = cx.cg.headStartPitch + (cx.cg.headEndPitch - cx.cg.headStartPitch) * frac;

    CG_DrawHead(cx, x, (*rect).y, (*rect).w, (*rect).h, (*cx.cg.snap).ps.clientNum, angles.as_mut_ptr());
}

unsafe fn CG_DrawSelectedPlayerHealth(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];

    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        if shader != 0 {
            trap_R_SetColor(vec4_opt(color));
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
            trap_R_SetColor(None);
        } else {
            com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), (*ci).health);
            let value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
            CG_Text_Paint(
                cx,
                (*rect).x + ((*rect).w - value as f32) / 2.0,
                (*rect).y + (*rect).h,
                scale,
                color,
                num.as_ptr(),
                0.0,
                0,
                textStyle,
            );
        }
    }
}

unsafe fn CG_DrawSelectedPlayerArmor(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];
    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        if (*ci).armor > 0 {
            if shader != 0 {
                trap_R_SetColor(vec4_opt(color));
                CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
                trap_R_SetColor(None);
            } else {
                com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), (*ci).armor);
                let value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
                CG_Text_Paint(
                    cx,
                    (*rect).x + ((*rect).w - value as f32) / 2.0,
                    (*rect).y + (*rect).h,
                    scale,
                    color,
                    num.as_ptr(),
                    0.0,
                    0,
                    textStyle,
                );
            }
        }
    }
}

pub unsafe extern "C-unwind" fn CG_StatusHandle(cx: Cx, task: c_int) -> qhandle_t {
    #[allow(unused_assignments)]
    let mut h: qhandle_t = cx.cgs.media.assaultShader;
    match task {
        TEAMTASK_OFFENSE => {
            h = cx.cgs.media.assaultShader;
        }
        TEAMTASK_DEFENSE => {
            h = cx.cgs.media.defendShader;
        }
        TEAMTASK_PATROL => {
            h = cx.cgs.media.patrolShader;
        }
        TEAMTASK_FOLLOW => {
            h = cx.cgs.media.followShader;
        }
        TEAMTASK_CAMP => {
            h = cx.cgs.media.campShader;
        }
        TEAMTASK_RETRIEVE => {
            h = cx.cgs.media.retrieveShader;
        }
        TEAMTASK_ESCORT => {
            h = cx.cgs.media.escortShader;
        }
        _ => {
            h = cx.cgs.media.assaultShader;
        }
    }
    h
}

unsafe fn CG_DrawSelectedPlayerStatus(cx: Cx, rect: *mut rectDef_t) {
    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        let h: qhandle_t;
        if cx.cgs.orderPending != 0 {
            // blink the icon
            if cx.cg.time > cx.cgs.orderTime.wrapping_sub(2500) && (cx.cg.time >> 9) & 1 != 0 {
                return;
            }
            h = CG_StatusHandle(cx, cx.cgs.currentOrder);
        } else {
            h = CG_StatusHandle(cx, (*ci).teamTask);
        }
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, h);
    }
}

unsafe fn CG_DrawPlayerStatus(cx: Cx, rect: *mut rectDef_t) {
    let ci = clientinfo(cx, (*cx.cg.snap).ps.clientNum);
    if !ci.is_null() {
        let h = CG_StatusHandle(cx, (*ci).teamTask);
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, h);
    }
}

unsafe fn CG_DrawSelectedPlayerName(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    voice: qboolean,
    textStyle: c_int,
) {
    let ci = clientinfo(
        cx,
        if voice != 0 { cx.cgs.currentVoiceClient } else { sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)) },
    );
    if !ci.is_null() {
        CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, (*ci).name.as_ptr(), 0.0, 0, textStyle);
    }
}

unsafe fn CG_DrawSelectedPlayerLocation(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        let mut p = CG_ConfigString(cx, CS_LOCATIONS.wrapping_add((*ci).location));
        if p.is_null() || *p == 0 {
            p = c!("unknown");
        }
        CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, p, 0.0, 0, textStyle);
    }
}

unsafe fn CG_DrawPlayerLocation(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let ci = clientinfo(cx, (*cx.cg.snap).ps.clientNum);
    if !ci.is_null() {
        let mut p = CG_ConfigString(cx, CS_LOCATIONS.wrapping_add((*ci).location));
        if p.is_null() || *p == 0 {
            p = c!("unknown");
        }
        CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, p, 0.0, 0, textStyle);
    }
}

unsafe fn CG_DrawSelectedPlayerWeapon(cx: Cx, rect: *mut rectDef_t) {
    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        if (*weaponInfo(cx, (*ci).curWeapon)).weaponIcon != 0 {
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, (*weaponInfo(cx, (*ci).curWeapon)).weaponIcon);
        } else {
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.deferShader);
        }
    }
}

unsafe fn CG_DrawPlayerScore(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];
    let mut value = (*cx.cg.snap).ps.persistant[PERS_SCORE as usize];

    if shader != 0 {
        trap_R_SetColor(vec4_opt(color));
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
        trap_R_SetColor(None);
    } else {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), value);
        value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
        CG_Text_Paint(
            cx,
            (*rect).x + ((*rect).w - value as f32) / 2.0,
            (*rect).y + (*rect).h,
            scale,
            color,
            num.as_ptr(),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn CG_DrawPlayerItem(cx: Cx, rect: *mut rectDef_t, _scale: f32, _draw2D: qboolean) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    let value = (*cx.cg.snap).ps.stats[STAT_HOLDABLE_ITEM as usize];
    if value != 0 {
        CG_RegisterItemVisuals(cx, value);

        if qtrue != 0 {
            CG_RegisterItemVisuals(cx, value);
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, (*itemInfo(cx, value)).icon);
        } else {
            VectorClear(angles.as_mut_ptr());
            origin[0] = 90.0;
            origin[1] = 0.0;
            origin[2] = -10.0;
            angles[YAW] = (((cx.cg.time & 2047) * 360) as f64 / 2048.0) as f32;
            CG_Draw3DModel(
                cx,
                (*rect).x,
                (*rect).y,
                (*rect).w,
                (*rect).h,
                (*itemInfo(cx, value)).models[0],
                0,
                origin.as_mut_ptr(),
                angles.as_mut_ptr(),
            );
        }
    }
}

unsafe fn CG_DrawSelectedPlayerPowerup(cx: Cx, rect: *mut rectDef_t, _draw2D: qboolean) {
    let ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
    if !ci.is_null() {
        let mut x = (*rect).x;
        let mut y = (*rect).y;

        for j in 0..PW_NUM_POWERUPS {
            if (*ci).powerups & (1 << j) != 0 {
                let item = BG_FindItemForPowerup(j);
                if !item.is_null() {
                    CG_DrawPic(cx, x, y, (*rect).w, (*rect).h, trap_R_RegisterShader(cstr((*item).icon)));
                    x += 3.0;
                    y += 3.0;
                    let _ = (x, y);
                    return;
                }
            }
        }
    }
}

unsafe fn CG_DrawSelectedPlayerHead(cx: Cx, rect: *mut rectDef_t, _draw2D: qboolean, voice: qboolean) {
    let mut origin: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    let ci = clientinfo(
        cx,
        if voice != 0 { cx.cgs.currentVoiceClient } else { sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)) },
    );

    if !ci.is_null() {
        if cx.cv.cg_draw3dIcons.integer != 0 {
            let cm: clipHandle_t = (*ci).headModel;
            if cm == 0 {
                return;
            }

            // offset the origin y and z to center the head
            trap_R_ModelBounds(cm, &mut mins, &mut maxs);

            origin[2] = (-0.5 * (mins[2] + maxs[2]) as f64) as f32;
            origin[1] = (0.5 * (mins[1] + maxs[1]) as f64) as f32;

            // calculate distance so the head nearly fills the box
            // assume heads are taller than wide
            let len = (0.7 * (maxs[2] - mins[2]) as f64) as f32;
            origin[0] = (len as f64 / 0.268) as f32; // len / tan( fov/2 )

            // allow per-model tweaking
            VectorAdd(origin.as_ptr(), (*ci).headOffset.as_ptr(), origin.as_mut_ptr());

            angles[PITCH] = 0.0;
            angles[YAW] = 180.0;
            angles[ROLL] = 0.0;

            CG_Draw3DModel(
                cx,
                (*rect).x,
                (*rect).y,
                (*rect).w,
                (*rect).h,
                (*ci).headModel,
                (*ci).headSkin,
                origin.as_mut_ptr(),
                angles.as_mut_ptr(),
            );
        } else if cx.cv.cg_drawIcons.integer != 0 {
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, (*ci).modelIcon);
        }

        // if they are deferred, draw a cross out
        if (*ci).deferred != 0 {
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.deferShader);
        }
    }
}

unsafe fn CG_DrawPlayerHealth(
    mut cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];

    let ps = addr_of_mut!((*cx.cg.snap).ps);

    let mut value = (*ps).stats[STAT_HEALTH as usize];

    if shader != 0 {
        trap_R_SetColor(vec4_opt(color));
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
        trap_R_SetColor(None);
    } else {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), value);
        value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
        CG_Text_Paint(
            cx,
            (*rect).x + ((*rect).w - value as f32) / 2.0,
            (*rect).y + (*rect).h,
            scale,
            color,
            num.as_ptr(),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn CG_DrawRedScore(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];
    if cx.cgs.scores1 == SCORE_NOT_PRESENT {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("-"));
    } else {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), cx.cgs.scores1);
    }
    let value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
    CG_Text_Paint(
        cx,
        (*rect).x + (*rect).w - value as f32,
        (*rect).y + (*rect).h,
        scale,
        color,
        num.as_ptr(),
        0.0,
        0,
        textStyle,
    );
}

unsafe fn CG_DrawBlueScore(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];

    if cx.cgs.scores2 == SCORE_NOT_PRESENT {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("-"));
    } else {
        com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), cx.cgs.scores2);
    }
    let value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
    CG_Text_Paint(
        cx,
        (*rect).x + (*rect).w - value as f32,
        (*rect).y + (*rect).h,
        scale,
        color,
        num.as_ptr(),
        0.0,
        0,
        textStyle,
    );
}

// FIXME: team name support
unsafe fn CG_DrawRedName(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    CG_Text_Paint(
        cx,
        (*rect).x,
        (*rect).y + (*rect).h,
        scale,
        color,
        addr_of!(cx.cv.cg_redTeamName.string) as *const c_char,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn CG_DrawBlueName(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    CG_Text_Paint(
        cx,
        (*rect).x,
        (*rect).y + (*rect).h,
        scale,
        color,
        addr_of!(cx.cv.cg_blueTeamName.string) as *const c_char,
        0.0,
        0,
        textStyle,
    );
}

unsafe fn CG_DrawBlueFlagName(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i = 0;
    while i < cx.cgs.maxclients {
        let ci = clientinfo(cx, i);
        if (*ci).infoValid != 0 && (*ci).team == TEAM_RED && (*ci).powerups & (1 << PW_BLUEFLAG) != 0 {
            CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, (*ci).name.as_ptr(), 0.0, 0, textStyle);
            return;
        }
        i += 1;
    }
}

unsafe fn CG_DrawBlueFlagStatus(cx: Cx, rect: *mut rectDef_t, shader: qhandle_t) {
    if cx.cgs.gametype != GT_CTF && cx.cgs.gametype != GT_1FCTF {
        if cx.cgs.gametype == GT_HARVESTER {
            let color: vec4_t = [0.0, 0.0, 1.0, 1.0];
            trap_R_SetColor(Some(&color));
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.blueCubeIcon);
            trap_R_SetColor(None);
        }
        return;
    }
    if shader != 0 {
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
    } else {
        let item = BG_FindItemForPowerup(PW_BLUEFLAG);
        if !item.is_null() {
            let color: vec4_t = [0.0, 0.0, 1.0, 1.0];
            trap_R_SetColor(Some(&color));
            if cx.cgs.blueflag >= 0 && cx.cgs.blueflag <= 2 {
                CG_DrawPic(
                    cx,
                    (*rect).x,
                    (*rect).y,
                    (*rect).w,
                    (*rect).h,
                    cx.cgs.media.flagShaders[cx.cgs.blueflag as usize],
                );
            } else {
                CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.flagShaders[0]);
            }
            trap_R_SetColor(None);
        }
    }
}

unsafe fn CG_DrawBlueFlagHead(cx: Cx, rect: *mut rectDef_t) {
    let mut i = 0;
    while i < cx.cgs.maxclients {
        let ci = clientinfo(cx, i);
        if (*ci).infoValid != 0 && (*ci).team == TEAM_RED && (*ci).powerups & (1 << PW_BLUEFLAG) != 0 {
            let mut angles: vec3_t = [0.0; 3];
            VectorClear(angles.as_mut_ptr());
            angles[YAW] = (180.0 + 20.0 * (cx.cg.time as f64 / 650.0).sin()) as f32;
            CG_DrawHead(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, 0, angles.as_mut_ptr());
            return;
        }
        i += 1;
    }
}

unsafe fn CG_DrawRedFlagName(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, textStyle: c_int) {
    let mut i = 0;
    while i < cx.cgs.maxclients {
        let ci = clientinfo(cx, i);
        if (*ci).infoValid != 0 && (*ci).team == TEAM_BLUE && (*ci).powerups & (1 << PW_REDFLAG) != 0 {
            CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, (*ci).name.as_ptr(), 0.0, 0, textStyle);
            return;
        }
        i += 1;
    }
}

unsafe fn CG_DrawRedFlagStatus(cx: Cx, rect: *mut rectDef_t, shader: qhandle_t) {
    if cx.cgs.gametype != GT_CTF && cx.cgs.gametype != GT_1FCTF {
        if cx.cgs.gametype == GT_HARVESTER {
            let color: vec4_t = [1.0, 0.0, 0.0, 1.0];
            trap_R_SetColor(Some(&color));
            CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.redCubeIcon);
            trap_R_SetColor(None);
        }
        return;
    }
    if shader != 0 {
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);
    } else {
        let item = BG_FindItemForPowerup(PW_REDFLAG);
        if !item.is_null() {
            let color: vec4_t = [1.0, 0.0, 0.0, 1.0];
            trap_R_SetColor(Some(&color));
            if cx.cgs.redflag >= 0 && cx.cgs.redflag <= 2 {
                CG_DrawPic(
                    cx,
                    (*rect).x,
                    (*rect).y,
                    (*rect).w,
                    (*rect).h,
                    cx.cgs.media.flagShaders[cx.cgs.redflag as usize],
                );
            } else {
                CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.flagShaders[0]);
            }
            trap_R_SetColor(None);
        }
    }
}

unsafe fn CG_DrawRedFlagHead(cx: Cx, rect: *mut rectDef_t) {
    let mut i = 0;
    while i < cx.cgs.maxclients {
        let ci = clientinfo(cx, i);
        if (*ci).infoValid != 0 && (*ci).team == TEAM_BLUE && (*ci).powerups & (1 << PW_REDFLAG) != 0 {
            let mut angles: vec3_t = [0.0; 3];
            VectorClear(angles.as_mut_ptr());
            angles[YAW] = (180.0 + 20.0 * (cx.cg.time as f64 / 650.0).sin()) as f32;
            CG_DrawHead(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, 0, angles.as_mut_ptr());
            return;
        }
        i += 1;
    }
}

unsafe fn CG_HarvesterSkulls(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    force2D: qboolean,
    textStyle: c_int,
) {
    let mut num = [0 as c_char; 16];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let handle: qhandle_t;
    let mut value = (*cx.cg.snap).ps.generic1;

    if cx.cgs.gametype != GT_HARVESTER {
        return;
    }

    if value > 99 {
        value = 99;
    }

    com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), value);
    value = CG_Text_Width(cx, num.as_ptr(), scale, 0);
    CG_Text_Paint(
        cx,
        (*rect).x + ((*rect).w - value as f32),
        (*rect).y + (*rect).h,
        scale,
        color,
        num.as_ptr(),
        0.0,
        0,
        textStyle,
    );

    if cx.cv.cg_drawIcons.integer != 0 {
        if force2D == 0 && cx.cv.cg_draw3dIcons.integer != 0 {
            VectorClear(angles.as_mut_ptr());
            origin[0] = 90.0;
            origin[1] = 0.0;
            origin[2] = -10.0;
            angles[YAW] = (((cx.cg.time & 2047) * 360) as f64 / 2048.0) as f32;
            if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
                handle = cx.cgs.media.redCubeModel;
            } else {
                handle = cx.cgs.media.blueCubeModel;
            }
            CG_Draw3DModel(cx, (*rect).x, (*rect).y, 35.0, 35.0, handle, 0, origin.as_mut_ptr(), angles.as_mut_ptr());
        } else {
            if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
                handle = cx.cgs.media.redCubeIcon;
            } else {
                handle = cx.cgs.media.blueCubeIcon;
            }
            CG_DrawPic(cx, (*rect).x + 3.0, (*rect).y + 16.0, 20.0, 20.0, handle);
        }
    }
}

unsafe fn CG_OneFlagStatus(cx: Cx, rect: *mut rectDef_t) {
    if cx.cgs.gametype != GT_1FCTF {
        return;
    } else {
        let item = BG_FindItemForPowerup(PW_NEUTRALFLAG);
        if !item.is_null() {
            if cx.cgs.flagStatus >= 0 && cx.cgs.flagStatus <= 4 {
                let mut color: vec4_t = [1.0, 1.0, 1.0, 1.0];
                let mut index = 0;
                if cx.cgs.flagStatus == FLAG_TAKEN_RED as c_int {
                    color[2] = 0.0;
                    color[1] = color[2];
                    index = 1;
                } else if cx.cgs.flagStatus == FLAG_TAKEN_BLUE as c_int {
                    color[1] = 0.0;
                    color[0] = color[1];
                    index = 1;
                } else if cx.cgs.flagStatus == FLAG_DROPPED as c_int {
                    index = 2;
                }
                trap_R_SetColor(Some(&color));
                CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, cx.cgs.media.flagShaders[index]);
            }
        }
    }
}

unsafe fn CG_DrawCTFPowerUp(cx: Cx, rect: *mut rectDef_t) {
    if cx.cgs.gametype < GT_CTF {
        return;
    }
    let value = (*cx.cg.snap).ps.stats[STAT_PERSISTANT_POWERUP as usize];
    if value != 0 {
        CG_RegisterItemVisuals(cx, value);
        CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, (*itemInfo(cx, value)).icon);
    }
}

unsafe fn CG_DrawTeamColor(cx: Cx, rect: *mut rectDef_t, color: *mut vec_t) {
    CG_DrawTeamBackground(
        cx,
        c_ftoi((*rect).x),
        c_ftoi((*rect).y),
        c_ftoi((*rect).w),
        c_ftoi((*rect).h),
        *color.add(3),
        (*cx.cg.snap).ps.persistant[PERS_TEAM as usize],
    );
}

unsafe fn CG_DrawAreaPowerUp(
    mut cx: Cx,
    rect: *mut rectDef_t,
    align: c_int,
    special: f32,
    scale: f32,
    color: *mut vec_t,
) {
    let mut num = [0 as c_char; 16];
    let mut sorted = [0 as c_int; MAX_POWERUPS as usize];
    let mut sortedTime = [0 as c_int; MAX_POWERUPS as usize];
    let mut active: c_int;
    let mut t: c_int;
    let mut f: f32;
    let mut r2 = rectDef_t { x: (*rect).x, y: (*rect).y, w: (*rect).w, h: (*rect).h };

    let inc: *mut f32 = if align == HUD_VERTICAL { addr_of_mut!(r2.y) } else { addr_of_mut!(r2.x) };

    let ps = addr_of_mut!((*cx.cg.snap).ps);

    if (*ps).stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    // sort the list by time remaining
    active = 0;
    for i in 0..MAX_POWERUPS {
        if (*ps).powerups[i as usize] == 0 {
            continue;
        }
        t = (*ps).powerups[i as usize].wrapping_sub(cx.cg.time);
        // ZOID--don't draw if the power up has unlimited time (999 seconds)
        // This is true of the CTF flags
        if t <= 0 || t >= 999000 {
            continue;
        }

        // insert into the list
        let mut j = 0;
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
    for i in 0..active {
        let item = BG_FindItemForPowerup(sorted[i as usize]);

        if !item.is_null() {
            t = (*ps).powerups[sorted[i as usize] as usize];
            if t.wrapping_sub(cx.cg.time) >= POWERUP_BLINKS * POWERUP_BLINK_TIME {
                trap_R_SetColor(None);
            } else {
                let mut modulate: vec4_t = [0.0; 4];

                f = t.wrapping_sub(cx.cg.time) as f32 / POWERUP_BLINK_TIME as f32;
                f -= c_ftoi(f) as f32;
                modulate[3] = f;
                modulate[2] = modulate[3];
                modulate[1] = modulate[2];
                modulate[0] = modulate[1];
                trap_R_SetColor(Some(&modulate));
            }

            CG_DrawPic(cx, r2.x, r2.y, (r2.w as f64 * 0.75) as f32, r2.h, trap_R_RegisterShader(cstr((*item).icon)));

            com_sprintf!(num.as_mut_ptr(), size_of_val(&num) as c_int, c!("%i"), sortedTime[i as usize] / 1000);
            CG_Text_Paint(
                cx,
                (r2.x as f64 + (r2.w as f64 * 0.75) + 3.0) as f32,
                r2.y + r2.h,
                scale,
                color,
                num.as_ptr(),
                0.0,
                0,
                0,
            );
            *inc += r2.w + special;
        }
    }
    trap_R_SetColor(None);
}

pub unsafe extern "C-unwind" fn CG_GetValue(mut cx: Cx, ownerDraw: c_int) -> f32 {
    let ci: *mut clientInfo_t;

    let cent = centity(cx, (*cx.cg.snap).ps.clientNum);
    let ps = addr_of_mut!((*cx.cg.snap).ps);

    match ownerDraw {
        CG_SELECTEDPLAYER_ARMOR => {
            ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
            return (*ci).armor as f32;
        }
        CG_SELECTEDPLAYER_HEALTH => {
            ci = clientinfo(cx, sortedTeamPlayer(cx, CG_GetSelectedPlayer(cx)));
            return (*ci).health as f32;
        }
        CG_PLAYER_ARMOR_VALUE => {
            return (*ps).stats[STAT_ARMOR as usize] as f32;
        }
        CG_PLAYER_AMMO_VALUE => {
            if (*cent).currentState.weapon != 0 {
                return *(addr_of!((*ps).ammo) as *const c_int).wrapping_offset((*cent).currentState.weapon as isize)
                    as f32;
            }
        }
        CG_PLAYER_SCORE => {
            return (*cx.cg.snap).ps.persistant[PERS_SCORE as usize] as f32;
        }
        CG_PLAYER_HEALTH => {
            return (*ps).stats[STAT_HEALTH as usize] as f32;
        }
        CG_RED_SCORE => {
            return cx.cgs.scores1 as f32;
        }
        CG_BLUE_SCORE => {
            return cx.cgs.scores2 as f32;
        }
        _ => {}
    }
    -1.0
}

/// CG_GetValue as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
pub unsafe extern "C-unwind" fn CG_GetValue_cb(ownerDraw: c_int) -> f32 {
    CG_GetValue(Cx::entry(), ownerDraw)
}

pub unsafe extern "C-unwind" fn CG_OtherTeamHasFlag(cx: Cx) -> qboolean {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        let team = (*cx.cg.snap).ps.persistant[PERS_TEAM as usize];
        if cx.cgs.gametype == GT_1FCTF {
            if team == TEAM_RED && cx.cgs.flagStatus == FLAG_TAKEN_BLUE as c_int {
                return qtrue;
            } else if team == TEAM_BLUE && cx.cgs.flagStatus == FLAG_TAKEN_RED as c_int {
                return qtrue;
            } else {
                return qfalse;
            }
        } else {
            if team == TEAM_RED && cx.cgs.redflag == FLAG_TAKEN as c_int {
                return qtrue;
            } else if team == TEAM_BLUE && cx.cgs.blueflag == FLAG_TAKEN as c_int {
                return qtrue;
            } else {
                return qfalse;
            }
        }
    }
    qfalse
}

pub unsafe extern "C-unwind" fn CG_YourTeamHasFlag(cx: Cx) -> qboolean {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        let team = (*cx.cg.snap).ps.persistant[PERS_TEAM as usize];
        if cx.cgs.gametype == GT_1FCTF {
            if team == TEAM_RED && cx.cgs.flagStatus == FLAG_TAKEN_RED as c_int {
                return qtrue;
            } else if team == TEAM_BLUE && cx.cgs.flagStatus == FLAG_TAKEN_BLUE as c_int {
                return qtrue;
            } else {
                return qfalse;
            }
        } else {
            if team == TEAM_RED && cx.cgs.blueflag == FLAG_TAKEN as c_int {
                return qtrue;
            } else if team == TEAM_BLUE && cx.cgs.redflag == FLAG_TAKEN as c_int {
                return qtrue;
            } else {
                return qfalse;
            }
        }
    }
    qfalse
}

// THINKABOUTME: should these be exclusive or inclusive..
//
pub unsafe extern "C-unwind" fn CG_OwnerDrawVisible(cx: Cx, flags: c_int) -> qboolean {
    if flags & CG_SHOW_TEAMINFO != 0 {
        return (cx.cv.cg_currentSelectedPlayer.integer == cx.numSortedTeamPlayers) as qboolean;
    }

    if flags & CG_SHOW_NOTEAMINFO != 0 {
        return (!(cx.cv.cg_currentSelectedPlayer.integer == cx.numSortedTeamPlayers)) as qboolean;
    }

    if flags & CG_SHOW_OTHERTEAMHASFLAG != 0 {
        return CG_OtherTeamHasFlag(cx);
    }

    if flags & CG_SHOW_YOURTEAMHASENEMYFLAG != 0 {
        return CG_YourTeamHasFlag(cx);
    }

    if flags & (CG_SHOW_BLUE_TEAM_HAS_REDFLAG | CG_SHOW_RED_TEAM_HAS_BLUEFLAG) != 0 {
        if flags & CG_SHOW_BLUE_TEAM_HAS_REDFLAG != 0
            && (cx.cgs.redflag == FLAG_TAKEN as c_int || cx.cgs.flagStatus == FLAG_TAKEN_RED as c_int)
        {
            return qtrue;
        } else if flags & CG_SHOW_RED_TEAM_HAS_BLUEFLAG != 0
            && (cx.cgs.blueflag == FLAG_TAKEN as c_int || cx.cgs.flagStatus == FLAG_TAKEN_BLUE as c_int)
        {
            return qtrue;
        }
        return qfalse;
    }

    if flags & CG_SHOW_ANYTEAMGAME != 0 {
        if cx.cgs.gametype >= GT_TEAM {
            return qtrue;
        }
    }

    if flags & CG_SHOW_ANYNONTEAMGAME != 0 {
        if cx.cgs.gametype < GT_TEAM {
            return qtrue;
        }
    }

    if flags & CG_SHOW_HARVESTER != 0 {
        if cx.cgs.gametype == GT_HARVESTER {
            return qtrue;
        } else {
            return qfalse;
        }
    }

    if flags & CG_SHOW_ONEFLAG != 0 {
        if cx.cgs.gametype == GT_1FCTF {
            return qtrue;
        } else {
            return qfalse;
        }
    }

    if flags & CG_SHOW_CTF != 0 {
        if cx.cgs.gametype == GT_CTF {
            return qtrue;
        }
    }

    if flags & CG_SHOW_OBELISK != 0 {
        if cx.cgs.gametype == GT_OBELISK {
            return qtrue;
        } else {
            return qfalse;
        }
    }

    if flags & CG_SHOW_HEALTHCRITICAL != 0 {
        if (*cx.cg.snap).ps.stats[STAT_HEALTH as usize] < 25 {
            return qtrue;
        }
    }

    if flags & CG_SHOW_HEALTHOK != 0 {
        if (*cx.cg.snap).ps.stats[STAT_HEALTH as usize] >= 25 {
            return qtrue;
        }
    }

    if flags & CG_SHOW_SINGLEPLAYER != 0 {
        if cx.cgs.gametype == GT_SINGLE_PLAYER {
            return qtrue;
        }
    }

    if flags & CG_SHOW_TOURNAMENT != 0 {
        if cx.cgs.gametype == GT_TOURNAMENT {
            return qtrue;
        }
    }

    if flags & CG_SHOW_DURINGINCOMINGVOICE != 0 {}

    if flags & CG_SHOW_IF_PLAYER_HAS_FLAG != 0 {
        if (*cx.cg.snap).ps.powerups[PW_REDFLAG as usize] != 0
            || (*cx.cg.snap).ps.powerups[PW_BLUEFLAG as usize] != 0
            || (*cx.cg.snap).ps.powerups[PW_NEUTRALFLAG as usize] != 0
        {
            return qtrue;
        }
    }
    qfalse
}

/// CG_OwnerDrawVisible as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
pub unsafe extern "C-unwind" fn CG_OwnerDrawVisible_cb(flags: c_int) -> qboolean {
    CG_OwnerDrawVisible(Cx::entry(), flags)
}

unsafe fn CG_DrawPlayerHasFlag(cx: Cx, rect: *mut rectDef_t, force2D: qboolean) {
    let adj: c_int = if force2D != 0 { 0 } else { 2 };
    let adj_f = adj as f32;
    if cx.cg.predictedPlayerState.powerups[PW_REDFLAG as usize] != 0 {
        CG_DrawFlagModel(
            cx,
            (*rect).x + adj_f,
            (*rect).y + adj_f,
            (*rect).w - adj_f,
            (*rect).h - adj_f,
            TEAM_RED,
            force2D,
        );
    } else if cx.cg.predictedPlayerState.powerups[PW_BLUEFLAG as usize] != 0 {
        CG_DrawFlagModel(
            cx,
            (*rect).x + adj_f,
            (*rect).y + adj_f,
            (*rect).w - adj_f,
            (*rect).h - adj_f,
            TEAM_BLUE,
            force2D,
        );
    } else if cx.cg.predictedPlayerState.powerups[PW_NEUTRALFLAG as usize] != 0 {
        CG_DrawFlagModel(
            cx,
            (*rect).x + adj_f,
            (*rect).y + adj_f,
            (*rect).w - adj_f,
            (*rect).h - adj_f,
            TEAM_FREE,
            force2D,
        );
    }
}

unsafe fn CG_DrawAreaSystemChat(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, _shader: qhandle_t) {
    CG_Text_Paint(
        cx,
        (*rect).x,
        (*rect).y + (*rect).h,
        scale,
        color,
        addr_of!(cx.systemChat) as *const c_char,
        0.0,
        0,
        0,
    );
}

unsafe fn CG_DrawAreaTeamChat(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, _shader: qhandle_t) {
    CG_Text_Paint(
        cx,
        (*rect).x,
        (*rect).y + (*rect).h,
        scale,
        color,
        addr_of!(cx.teamChat1) as *const c_char,
        0.0,
        0,
        0,
    );
}

unsafe fn CG_DrawAreaChat(cx: Cx, rect: *mut rectDef_t, scale: f32, color: *mut vec_t, _shader: qhandle_t) {
    CG_Text_Paint(
        cx,
        (*rect).x,
        (*rect).y + (*rect).h,
        scale,
        color,
        addr_of!(cx.teamChat2) as *const c_char,
        0.0,
        0,
        0,
    );
}

pub unsafe extern "C-unwind" fn CG_GetKillerText(cx: Cx) -> *const c_char {
    let mut s: *const c_char = c!("");
    if cx.cg.killerName[0] != 0 {
        s = va!(c!("Fragged by %s"), cx.cg.killerName.as_ptr());
    }
    s
}

unsafe fn CG_DrawKiller(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    // fragged by ... line
    if cx.cg.killerName[0] != 0 {
        let x: c_int = c_ftoi((*rect).x + (*rect).w / 2.0);
        CG_Text_Paint(
            cx,
            x.wrapping_sub(CG_Text_Width(cx, CG_GetKillerText(cx), scale, 0) / 2) as f32,
            (*rect).y + (*rect).h,
            scale,
            color,
            CG_GetKillerText(cx),
            0.0,
            0,
            textStyle,
        );
    }
}

unsafe fn CG_DrawCapFragLimit(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    let limit = if cx.cgs.gametype >= GT_CTF { cx.cgs.capturelimit } else { cx.cgs.fraglimit };
    CG_Text_Paint(cx, (*rect).x, (*rect).y, scale, color, va!(c!("%2i"), limit), 0.0, 0, textStyle);
}

unsafe fn CG_Draw1stPlace(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    if cx.cgs.scores1 != SCORE_NOT_PRESENT {
        CG_Text_Paint(cx, (*rect).x, (*rect).y, scale, color, va!(c!("%2i"), cx.cgs.scores1), 0.0, 0, textStyle);
    }
}

unsafe fn CG_Draw2ndPlace(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    if cx.cgs.scores2 != SCORE_NOT_PRESENT {
        CG_Text_Paint(cx, (*rect).x, (*rect).y, scale, color, va!(c!("%2i"), cx.cgs.scores2), 0.0, 0, textStyle);
    }
}

pub unsafe extern "C-unwind" fn CG_GetGameStatusText(cx: Cx) -> *const c_char {
    let mut s: *const c_char = c!("");
    if cx.cgs.gametype < GT_TEAM {
        if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] != TEAM_SPECTATOR {
            s = va!(
                c!("%s place with %i"),
                CG_PlaceString(cx, (*cx.cg.snap).ps.persistant[PERS_RANK as usize].wrapping_add(1)),
                (*cx.cg.snap).ps.persistant[PERS_SCORE as usize],
            );
        }
    } else {
        if cx.cg.teamScores[0] == cx.cg.teamScores[1] {
            s = va!(c!("Teams are tied at %i"), cx.cg.teamScores[0]);
        } else if cx.cg.teamScores[0] >= cx.cg.teamScores[1] {
            s = va!(c!("Red leads Blue, %i to %i"), cx.cg.teamScores[0], cx.cg.teamScores[1]);
        } else {
            s = va!(c!("Blue leads Red, %i to %i"), cx.cg.teamScores[1], cx.cg.teamScores[0]);
        }
    }
    s
}

unsafe fn CG_DrawGameStatus(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, CG_GetGameStatusText(cx), 0.0, 0, textStyle);
}

pub unsafe extern "C-unwind" fn CG_GameTypeString(cx: Cx) -> *const c_char {
    if cx.cgs.gametype == GT_FFA {
        return c!("Free For All");
    } else if cx.cgs.gametype == GT_TEAM {
        return c!("Team Deathmatch");
    } else if cx.cgs.gametype == GT_CTF {
        return c!("Capture the Flag");
    } else if cx.cgs.gametype == GT_1FCTF {
        return c!("One Flag CTF");
    } else if cx.cgs.gametype == GT_OBELISK {
        return c!("Overload");
    } else if cx.cgs.gametype == GT_HARVESTER {
        return c!("Harvester");
    }
    c!("")
}

unsafe fn CG_DrawGameType(
    cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
    textStyle: c_int,
) {
    CG_Text_Paint(cx, (*rect).x, (*rect).y + (*rect).h, scale, color, CG_GameTypeString(cx), 0.0, 0, textStyle);
}

unsafe fn CG_Text_Paint_Limit(
    mut cx: Cx,
    maxX: *mut f32,
    mut x: f32,
    y: f32,
    scale: f32,
    color: *mut vec_t,
    text: *const c_char,
    adjust: f32,
    limit: c_int,
) {
    let mut len: c_int;
    let mut count: c_int;
    let mut newColor: vec4_t;
    let mut glyph: *mut glyphInfo_t;
    if !text.is_null() {
        // TTimo: FIXME
        //    const unsigned char *s = text; // bk001206 - unsigned
        let mut s: *const c_char = text;
        let max: f32 = *maxX;
        let useScale: f32;
        let mut font: *mut fontInfo_t = addr_of_mut!(cx.cgDC.Assets.textFont);
        if scale <= cx.cv.cg_smallFont.value {
            font = addr_of_mut!(cx.cgDC.Assets.smallFont);
        } else if scale > cx.cv.cg_bigFont.value {
            font = addr_of_mut!(cx.cgDC.Assets.bigFont);
        }
        useScale = scale * (*font).glyphScale;
        trap_R_SetColor(vec4_opt(color));
        len = strlen(text) as c_int;
        if limit > 0 && len > limit {
            len = limit;
        }
        count = 0;
        while !s.is_null() && *s != 0 && count < len {
            // (int)*s is signed: a byte from 0x80 up indexes before the
            // table, as in the C (see the module doc)
            glyph = (addr_of_mut!((*font).glyphs) as *mut glyphInfo_t).wrapping_offset(*s as isize); // TTimo: FIXME: getting nasty warnings without the cast, hopefully this doesn't break the VM build
            if Q_IsColorString(s) {
                let t = &*addr_of!(g_color_table);
                newColor = t[ColorIndex(*s.add(1) as c_int) as usize];
                newColor[3] = *color.add(3);
                trap_R_SetColor(Some(&newColor));
                s = s.add(2);
                continue;
            } else {
                let yadj: f32 = useScale * (*glyph).top as f32;
                if CG_Text_Width(cx, s, useScale, 1) as f32 + x > max {
                    *maxX = 0.0;
                    break;
                }
                CG_Text_PaintChar(
                    cx,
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
                x += ((*glyph).xSkip as f32 * useScale) + adjust;
                *maxX = x;
                count += 1;
                s = s.add(1);
            }
        }
        trap_R_SetColor(None);
    }
}

const PIC_WIDTH: c_int = 12;

pub unsafe extern "C-unwind" fn CG_DrawNewTeamInfo(
    cx: Cx,
    rect: *mut rectDef_t,
    _text_x: f32,
    text_y: f32,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
) {
    let mut xx: c_int;
    let mut y: f32;
    let mut len: c_int;
    let count: c_int;
    let mut p: *const c_char;
    let mut hcolor: vec4_t = [0.0; 4];
    let mut pwidth: f32;
    let mut lwidth: f32;
    let mut maxx: f32;
    let mut leftOver: f32;
    let mut ci: *mut clientInfo_t;
    let mut h: qhandle_t;

    // max player name width
    pwidth = 0.0;
    count = if cx.numSortedTeamPlayers > 8 { 8 } else { cx.numSortedTeamPlayers };
    for i in 0..count {
        ci = clientinfo(cx, sortedTeamPlayer(cx, i));
        if (*ci).infoValid != 0 && (*ci).team == (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] {
            len = CG_Text_Width(cx, (*ci).name.as_ptr(), scale, 0);
            if len as f32 > pwidth {
                pwidth = len as f32;
            }
        }
    }

    // max location name width
    lwidth = 0.0;
    for i in 1..MAX_LOCATIONS {
        p = CG_ConfigString(cx, CS_LOCATIONS + i);
        if !p.is_null() && *p != 0 {
            len = CG_Text_Width(cx, p, scale, 0);
            if len as f32 > lwidth {
                lwidth = len as f32;
            }
        }
    }
    let _ = (pwidth, lwidth);

    y = (*rect).y;

    for i in 0..count {
        ci = clientinfo(cx, sortedTeamPlayer(cx, i));
        if (*ci).infoValid != 0 && (*ci).team == (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] {
            xx = c_ftoi((*rect).x + 1.0);
            for j in 0..=PW_NUM_POWERUPS {
                if (*ci).powerups & (1 << j) != 0 {
                    let item = BG_FindItemForPowerup(j);

                    if !item.is_null() {
                        CG_DrawPic(
                            cx,
                            xx as f32,
                            y,
                            PIC_WIDTH as f32,
                            PIC_WIDTH as f32,
                            trap_R_RegisterShader(cstr((*item).icon)),
                        );
                        xx = xx.wrapping_add(PIC_WIDTH);
                    }
                }
            }

            // FIXME: max of 3 powerups shown properly
            xx = c_ftoi((*rect).x + (PIC_WIDTH * 3) as f32 + 2.0);

            CG_GetColorForHealth((*ci).health, (*ci).armor, hcolor.as_mut_ptr());
            trap_R_SetColor(Some(&hcolor));
            CG_DrawPic(
                cx,
                xx as f32,
                y + 1.0,
                (PIC_WIDTH - 2) as f32,
                (PIC_WIDTH - 2) as f32,
                cx.cgs.media.heartShader,
            );

            //Com_sprintf (st, sizeof(st), "%3i %3i", ci->health,	ci->armor);
            //CG_Text_Paint(xx, y + text_y, scale, hcolor, st, 0, 0);

            // draw weapon icon
            xx = xx.wrapping_add(PIC_WIDTH + 1);

            // weapon used is not that useful, use the space for task
            // (#if 0 in the C: the selected weapon's icon, or the defer shader)

            trap_R_SetColor(None);
            if cx.cgs.orderPending != 0 {
                // blink the icon
                if cx.cg.time > cx.cgs.orderTime.wrapping_sub(2500) && (cx.cg.time >> 9) & 1 != 0 {
                    h = 0;
                } else {
                    h = CG_StatusHandle(cx, cx.cgs.currentOrder);
                }
            } else {
                h = CG_StatusHandle(cx, (*ci).teamTask);
            }

            if h != 0 {
                CG_DrawPic(cx, xx as f32, y, PIC_WIDTH as f32, PIC_WIDTH as f32, h);
            }

            xx = xx.wrapping_add(PIC_WIDTH + 1);

            leftOver = (*rect).w - xx as f32;
            maxx = xx as f32 + leftOver / 3.0;

            CG_Text_Paint_Limit(cx, &mut maxx, xx as f32, y + text_y, scale, color, (*ci).name.as_ptr(), 0.0, 0);

            p = CG_ConfigString(cx, CS_LOCATIONS.wrapping_add((*ci).location));
            if p.is_null() || *p == 0 {
                p = c!("unknown");
            }

            xx = c_ftoi(xx as f32 + (leftOver / 3.0 + 2.0));
            maxx = (*rect).w - 4.0;

            CG_Text_Paint_Limit(cx, &mut maxx, xx as f32, y + text_y, scale, color, p, 0.0, 0);
            y += text_y + 2.0;
            if y + text_y + 2.0 > (*rect).y + (*rect).h {
                break;
            }
        }
    }
}

pub unsafe extern "C-unwind" fn CG_DrawTeamSpectators(
    mut cx: Cx,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    _shader: qhandle_t,
) {
    if cx.cg.spectatorLen != 0 {
        let mut maxX: f32;

        if cx.cg.spectatorWidth == -1.0 {
            cx.cg.spectatorWidth = 0.0;
            cx.cg.spectatorPaintX = c_ftoi((*rect).x + 1.0);
            cx.cg.spectatorPaintX2 = -1;
        }

        if cx.cg.spectatorOffset > cx.cg.spectatorLen {
            cx.cg.spectatorOffset = 0;
            cx.cg.spectatorPaintX = c_ftoi((*rect).x + 1.0);
            cx.cg.spectatorPaintX2 = -1;
        }

        let list = addr_of_mut!(cx.cg.spectatorList) as *mut c_char;

        if cx.cg.time > cx.cg.spectatorTime {
            cx.cg.spectatorTime = cx.cg.time.wrapping_add(10);
            if cx.cg.spectatorPaintX as f32 <= (*rect).x + 2.0 {
                if cx.cg.spectatorOffset < cx.cg.spectatorLen {
                    cx.cg.spectatorPaintX = cx.cg.spectatorPaintX.wrapping_add(
                        CG_Text_Width(cx, list.wrapping_offset(cx.cg.spectatorOffset as isize), scale, 1)
                            .wrapping_sub(1),
                    );
                    cx.cg.spectatorOffset = cx.cg.spectatorOffset.wrapping_add(1);
                } else {
                    cx.cg.spectatorOffset = 0;
                    if cx.cg.spectatorPaintX2 >= 0 {
                        cx.cg.spectatorPaintX = cx.cg.spectatorPaintX2;
                    } else {
                        cx.cg.spectatorPaintX = c_ftoi((*rect).x + (*rect).w - 2.0);
                    }
                    cx.cg.spectatorPaintX2 = -1;
                }
            } else {
                cx.cg.spectatorPaintX = cx.cg.spectatorPaintX.wrapping_sub(1);
                if cx.cg.spectatorPaintX2 >= 0 {
                    cx.cg.spectatorPaintX2 = cx.cg.spectatorPaintX2.wrapping_sub(1);
                }
            }
        }

        maxX = (*rect).x + (*rect).w - 2.0;
        CG_Text_Paint_Limit(
            cx,
            &mut maxX,
            cx.cg.spectatorPaintX as f32,
            (*rect).y + (*rect).h - 3.0,
            scale,
            color,
            list.wrapping_offset(cx.cg.spectatorOffset as isize),
            0.0,
            0,
        );
        if cx.cg.spectatorPaintX2 >= 0 {
            let mut maxX2: f32 = (*rect).x + (*rect).w - 2.0;
            CG_Text_Paint_Limit(
                cx,
                &mut maxX2,
                cx.cg.spectatorPaintX2 as f32,
                (*rect).y + (*rect).h - 3.0,
                scale,
                color,
                list,
                0.0,
                cx.cg.spectatorOffset,
            );
        }
        if cx.cg.spectatorOffset != 0 && maxX > 0.0 {
            // if we have an offset ( we are skipping the first part of the string ) and we fit the string
            if cx.cg.spectatorPaintX2 == -1 {
                cx.cg.spectatorPaintX2 = c_ftoi((*rect).x + (*rect).w - 2.0);
            }
        } else {
            cx.cg.spectatorPaintX2 = -1;
        }
    }
}

pub unsafe extern "C-unwind" fn CG_DrawMedal(
    mut cx: Cx,
    ownerDraw: c_int,
    rect: *mut rectDef_t,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
) {
    let score: *mut score_t =
        (addr_of_mut!(cx.cg.scores) as *mut score_t).wrapping_offset(cx.cg.selectedScore as isize);
    let mut value: f32 = 0.0;
    let mut text: *mut c_char = null_mut();
    *color.add(3) = 0.25;

    match ownerDraw {
        CG_ACCURACY => {
            value = (*score).accuracy as f32;
        }
        CG_ASSISTS => {
            value = (*score).assistCount as f32;
        }
        CG_DEFEND => {
            value = (*score).defendCount as f32;
        }
        CG_EXCELLENT => {
            value = (*score).excellentCount as f32;
        }
        CG_IMPRESSIVE => {
            value = (*score).impressiveCount as f32;
        }
        CG_PERFECT => {
            // an int, as the port had it (q3types' qboolean is unsigned)
            value = (*score).perfect as c_int as f32;
        }
        CG_GAUNTLET => {
            value = (*score).guantletCount as f32;
        }
        CG_CAPTURES => {
            value = (*score).captures as f32;
        }
        _ => {}
    }

    if value > 0.0 {
        if ownerDraw != CG_PERFECT {
            if ownerDraw == CG_ACCURACY {
                text = va!(c!("%i%%"), c_ftoi(value));
                if value > 50.0 {
                    *color.add(3) = 1.0;
                }
            } else {
                text = va!(c!("%i"), c_ftoi(value));
                *color.add(3) = 1.0;
            }
        } else {
            if value != 0.0 {
                *color.add(3) = 1.0;
            }
            text = c!("Wow") as *mut c_char;
        }
    }

    trap_R_SetColor(vec4_opt(color));
    CG_DrawPic(cx, (*rect).x, (*rect).y, (*rect).w, (*rect).h, shader);

    if !text.is_null() {
        *color.add(3) = 1.0;
        value = CG_Text_Width(cx, text, scale, 0) as f32;
        CG_Text_Paint(
            cx,
            (*rect).x + ((*rect).w - value) / 2.0,
            (*rect).y + (*rect).h + 10.0,
            scale,
            color,
            text,
            0.0,
            0,
            0,
        );
    }
    trap_R_SetColor(None);
}

//
pub unsafe extern "C-unwind" fn CG_OwnerDraw(
    cx: Cx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text_x: f32,
    text_y: f32,
    ownerDraw: c_int,
    ownerDrawFlags: c_int,
    align: c_int,
    special: f32,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    if cx.cv.cg_drawStatus.integer == 0 {
        return;
    }

    //if (ownerDrawFlags != 0 && !CG_OwnerDrawVisible(ownerDrawFlags)) {
    //	return;
    //}

    let mut rect = rectDef_t { x, y, w, h };
    let rect: *mut rectDef_t = &mut rect;

    match ownerDraw {
        CG_PLAYER_ARMOR_ICON => CG_DrawPlayerArmorIcon(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean),
        CG_PLAYER_ARMOR_ICON2D => CG_DrawPlayerArmorIcon(cx, rect, qtrue),
        CG_PLAYER_ARMOR_VALUE => CG_DrawPlayerArmorValue(cx, rect, scale, color, shader, textStyle),
        CG_PLAYER_AMMO_ICON => CG_DrawPlayerAmmoIcon(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean),
        CG_PLAYER_AMMO_ICON2D => CG_DrawPlayerAmmoIcon(cx, rect, qtrue),
        CG_PLAYER_AMMO_VALUE => CG_DrawPlayerAmmoValue(cx, rect, scale, color, shader, textStyle),
        CG_SELECTEDPLAYER_HEAD => {
            CG_DrawSelectedPlayerHead(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean, qfalse)
        }
        CG_VOICE_HEAD => CG_DrawSelectedPlayerHead(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean, qtrue),
        CG_VOICE_NAME => CG_DrawSelectedPlayerName(cx, rect, scale, color, qtrue, textStyle),
        CG_SELECTEDPLAYER_STATUS => CG_DrawSelectedPlayerStatus(cx, rect),
        CG_SELECTEDPLAYER_ARMOR => CG_DrawSelectedPlayerArmor(cx, rect, scale, color, shader, textStyle),
        CG_SELECTEDPLAYER_HEALTH => CG_DrawSelectedPlayerHealth(cx, rect, scale, color, shader, textStyle),
        CG_SELECTEDPLAYER_NAME => CG_DrawSelectedPlayerName(cx, rect, scale, color, qfalse, textStyle),
        CG_SELECTEDPLAYER_LOCATION => CG_DrawSelectedPlayerLocation(cx, rect, scale, color, textStyle),
        CG_SELECTEDPLAYER_WEAPON => CG_DrawSelectedPlayerWeapon(cx, rect),
        CG_SELECTEDPLAYER_POWERUP => {
            CG_DrawSelectedPlayerPowerup(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean)
        }
        CG_PLAYER_HEAD => CG_DrawPlayerHead(cx, rect, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean),
        CG_PLAYER_ITEM => CG_DrawPlayerItem(cx, rect, scale, (ownerDrawFlags & CG_SHOW_2DONLY) as qboolean),
        CG_PLAYER_SCORE => CG_DrawPlayerScore(cx, rect, scale, color, shader, textStyle),
        CG_PLAYER_HEALTH => CG_DrawPlayerHealth(cx, rect, scale, color, shader, textStyle),
        CG_RED_SCORE => CG_DrawRedScore(cx, rect, scale, color, shader, textStyle),
        CG_BLUE_SCORE => CG_DrawBlueScore(cx, rect, scale, color, shader, textStyle),
        CG_RED_NAME => CG_DrawRedName(cx, rect, scale, color, textStyle),
        CG_BLUE_NAME => CG_DrawBlueName(cx, rect, scale, color, textStyle),
        CG_BLUE_FLAGHEAD => CG_DrawBlueFlagHead(cx, rect),
        CG_BLUE_FLAGSTATUS => CG_DrawBlueFlagStatus(cx, rect, shader),
        CG_BLUE_FLAGNAME => CG_DrawBlueFlagName(cx, rect, scale, color, textStyle),
        CG_RED_FLAGHEAD => CG_DrawRedFlagHead(cx, rect),
        CG_RED_FLAGSTATUS => CG_DrawRedFlagStatus(cx, rect, shader),
        CG_RED_FLAGNAME => CG_DrawRedFlagName(cx, rect, scale, color, textStyle),
        CG_HARVESTER_SKULLS => CG_HarvesterSkulls(cx, rect, scale, color, qfalse, textStyle),
        CG_HARVESTER_SKULLS2D => CG_HarvesterSkulls(cx, rect, scale, color, qtrue, textStyle),
        CG_ONEFLAG_STATUS => CG_OneFlagStatus(cx, rect),
        CG_PLAYER_LOCATION => CG_DrawPlayerLocation(cx, rect, scale, color, textStyle),
        CG_TEAM_COLOR => CG_DrawTeamColor(cx, rect, color),
        CG_CTF_POWERUP => CG_DrawCTFPowerUp(cx, rect),
        CG_AREA_POWERUP => CG_DrawAreaPowerUp(cx, rect, align, special, scale, color),
        CG_PLAYER_STATUS => CG_DrawPlayerStatus(cx, rect),
        CG_PLAYER_HASFLAG => CG_DrawPlayerHasFlag(cx, rect, qfalse),
        CG_PLAYER_HASFLAG2D => CG_DrawPlayerHasFlag(cx, rect, qtrue),
        CG_AREA_SYSTEMCHAT => CG_DrawAreaSystemChat(cx, rect, scale, color, shader),
        CG_AREA_TEAMCHAT => CG_DrawAreaTeamChat(cx, rect, scale, color, shader),
        CG_AREA_CHAT => CG_DrawAreaChat(cx, rect, scale, color, shader),
        CG_GAME_TYPE => CG_DrawGameType(cx, rect, scale, color, shader, textStyle),
        CG_GAME_STATUS => CG_DrawGameStatus(cx, rect, scale, color, shader, textStyle),
        CG_KILLER => CG_DrawKiller(cx, rect, scale, color, shader, textStyle),
        CG_ACCURACY | CG_ASSISTS | CG_DEFEND | CG_EXCELLENT | CG_IMPRESSIVE | CG_PERFECT | CG_GAUNTLET
        | CG_CAPTURES => CG_DrawMedal(cx, ownerDraw, rect, scale, color, shader),
        CG_SPECTATORS => CG_DrawTeamSpectators(cx, rect, scale, color, shader),
        CG_TEAMINFO => {
            if cx.cv.cg_currentSelectedPlayer.integer == cx.numSortedTeamPlayers {
                CG_DrawNewTeamInfo(cx, rect, text_x, text_y, scale, color, shader);
            }
        }
        CG_CAPFRAGLIMIT => CG_DrawCapFragLimit(cx, rect, scale, color, shader, textStyle),
        CG_1STPLACE => CG_Draw1stPlace(cx, rect, scale, color, shader, textStyle),
        CG_2NDPLACE => CG_Draw2ndPlace(cx, rect, scale, color, shader, textStyle),
        _ => {}
    }
}

/// CG_OwnerDraw as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
pub unsafe extern "C-unwind" fn CG_OwnerDraw_cb(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text_x: f32,
    text_y: f32,
    ownerDraw: c_int,
    ownerDrawFlags: c_int,
    align: c_int,
    special: f32,
    scale: f32,
    color: *mut vec_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    CG_OwnerDraw(
        Cx::entry(),
        x,
        y,
        w,
        h,
        text_x,
        text_y,
        ownerDraw,
        ownerDrawFlags,
        align,
        special,
        scale,
        color,
        shader,
        textStyle,
    )
}

pub unsafe extern "C-unwind" fn CG_MouseEvent(mut cx: Cx, x: c_int, y: c_int) {
    if (cx.cg.predictedPlayerState.pm_type == PM_NORMAL || cx.cg.predictedPlayerState.pm_type == PM_SPECTATOR)
        && cx.cg.showScores == qfalse
    {
        trap_Key_SetCatcher(0);
        return;
    }

    cx.cgs.cursorX = cx.cgs.cursorX.wrapping_add(x);
    if cx.cgs.cursorX < 0 {
        cx.cgs.cursorX = 0;
    } else if cx.cgs.cursorX > 640 {
        cx.cgs.cursorX = 640;
    }

    cx.cgs.cursorY = cx.cgs.cursorY.wrapping_add(y);
    if cx.cgs.cursorY < 0 {
        cx.cgs.cursorY = 0;
    } else if cx.cgs.cursorY > 480 {
        cx.cgs.cursorY = 480;
    }

    let n = Display_CursorType(cx.cgs.cursorX, cx.cgs.cursorY);
    cx.cgs.activeCursor = 0;
    if n == CURSOR_ARROW {
        cx.cgs.activeCursor = cx.cgs.media.selectCursor;
    } else if n == CURSOR_SIZER {
        cx.cgs.activeCursor = cx.cgs.media.sizeCursor;
    }

    if !cx.cgs.capturedItem.is_null() {
        Display_MouseMove(cx.cgs.capturedItem, x, y);
    } else {
        Display_MouseMove(null_mut(), cx.cgs.cursorX, cx.cgs.cursorY);
    }
}

/*
==================
CG_HideTeamMenus
==================

*/
pub unsafe extern "C-unwind" fn CG_HideTeamMenu() {
    Menus_CloseByName(c!("teamMenu"));
    Menus_CloseByName(c!("getMenu"));
}

/*
==================
CG_EventHandling
==================
 type 0 - no event handling
      1 - team menu
      2 - hud editor

*/
pub unsafe extern "C-unwind" fn CG_EventHandling(mut cx: Cx, type_: c_int) {
    cx.cgs.eventHandling = type_ as qboolean;
    if type_ == CGAME_EVENT_NONE as c_int {
        CG_HideTeamMenu();
    } else if type_ == CGAME_EVENT_TEAMMENU as c_int {
        //CG_ShowTeamMenu();
    } else if type_ == CGAME_EVENT_SCOREBOARD as c_int {
    }
}

pub unsafe extern "C-unwind" fn CG_KeyEvent(mut cx: Cx, key: c_int, down: qboolean) {
    if down == 0 {
        return;
    }

    if cx.cg.predictedPlayerState.pm_type == PM_NORMAL
        || (cx.cg.predictedPlayerState.pm_type == PM_SPECTATOR && cx.cg.showScores == qfalse)
    {
        CG_EventHandling(cx, CGAME_EVENT_NONE as c_int);
        trap_Key_SetCatcher(0);
        return;
    }

    //if (key == trap_Key_GetKey("teamMenu") || !Display_CaptureItem(cgs.cursorX, cgs.cursorY)) {
    // if we see this then we should always be visible
    //  CG_EventHandling(CGAME_EVENT_NONE);
    //  trap_Key_SetCatcher(0);
    //}

    Display_HandleKey(key, down, cx.cgs.cursorX, cx.cgs.cursorY);

    if !cx.cgs.capturedItem.is_null() {
        cx.cgs.capturedItem = null_mut();
    } else {
        if key == K_MOUSE2 as c_int && down != 0 {
            cx.cgs.capturedItem = Display_CaptureItem(cx.cgs.cursorX, cx.cgs.cursorY);
        }
    }
}

pub unsafe extern "C-unwind" fn CG_ShowResponseHead(mut cx: Cx) {
    Menus_OpenByName(c!("voiceMenu"));
    trap_Cvar_Set(c"cl_conXOffset", c"72");
    cx.cg.voiceTime = cx.cg.time;
}

pub unsafe extern "C-unwind" fn CG_RunMenuScript(_args: *mut *mut c_char) {}

pub unsafe extern "C-unwind" fn CG_GetTeamColor(cx: Cx, color: *mut vec4_t) {
    if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_RED {
        (*color)[0] = 1.0;
        (*color)[3] = 0.25;
        (*color)[2] = 0.0;
        (*color)[1] = (*color)[2];
    } else if (*cx.cg.snap).ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
        (*color)[1] = 0.0;
        (*color)[0] = (*color)[1];
        (*color)[2] = 1.0;
        (*color)[3] = 0.25;
    } else {
        (*color)[2] = 0.0;
        (*color)[0] = (*color)[2];
        (*color)[1] = 0.17;
        (*color)[3] = 0.25;
    }
}

/// CG_GetTeamColor as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
pub unsafe extern "C-unwind" fn CG_GetTeamColor_cb(color: *mut vec4_t) {
    CG_GetTeamColor(Cx::entry(), color)
}
