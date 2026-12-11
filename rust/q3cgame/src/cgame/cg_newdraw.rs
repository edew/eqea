//! cg_newdraw.c: the missionpack HUD's owner-draws (the menu items of the
//! hud menus whose drawing is done by the cgame: health, armor, ammo,
//! heads, flags, the selected team mate, team chat, medals, the scrolling
//! spectator list, ...), the team-order selection (CG_SelectNextPlayer,
//! CG_CheckOrderPending), and the cgame's mouse and key handling through
//! the ui_shared.c Display_* functions. Compiled only in missionpack.
//!
//! Everything here is safe except the calls into ui_shared (Display_*,
//! Menus_*, pointer-based C ports) and the `*_cb` functions ui_shared's
//! display context calls back through.
//!
//! Found in the C:
//! - CG_SetPrintString strcpys its argument into the 256-byte chat lines
//!   with no bound; nothing calls it, so it is gone.
//! - CG_Text_Paint_Limit indexes the font's glyph table with a signed char:
//!   a byte from 0x80 up gives a negative index. The port takes the char as
//!   unsigned, as cg_draw.rs does.
//! - CG_CheckOrderPending indexes sortedTeamPlayers with
//!   cg_currentSelectedPlayer, unchecked (a cvar the player can set), as do
//!   the selected-player draws (sortedTeamPlayers[numSortedTeamPlayers] is
//!   one past the array) with cgs.currentVoiceClient and a client's
//!   curWeapon, and CG_DrawMedal with cg.selectedScore. The port checks the
//!   index: an out of range selected or voice player draws nothing, an out
//!   of range team player number reads as 0 in CG_CheckOrderPending, an
//!   out of range curWeapon draws the deferShader (as cg_draw.rs does), an
//!   out of range selectedScore draws a medal of 0.
//! - CG_CheckOrderPending sends "cmd vsay_team %s" with a NULL p2 when the
//!   current order is none of the known tasks; glibc prints "(null)", and
//!   the port formats that text.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CString;

// set in CG_ParseTeamInfo

//static char systemChat[256];
//static char teamChat1[256];
//static char teamChat2[256];

/// `sortedTeamPlayers[n]`, if `n` is in the array
fn sortedTeamPlayer(cx: &CgState, n: c_int) -> Option<c_int> {
    usize::try_from(n).ok().and_then(|n| cx.sortedTeamPlayers.get(n).copied())
}

/// `cgs.clientinfo + n`: the client number, if it is one
fn client(cx: &CgState, n: c_int) -> Option<usize> {
    usize::try_from(n).ok().filter(|&n| n < cx.cgs.clientinfo.len())
}

/// the client `sortedTeamPlayers[CG_GetSelectedPlayer()]` names
fn selected_client(cx: Cx) -> Option<usize> {
    let sel = CG_GetSelectedPlayer(cx);
    let n = sortedTeamPlayer(cx, sel)?;
    client(cx, n)
}

/// the client the voice (or selected player) draws name
fn selected_or_voice(cx: Cx, voice: qboolean) -> Option<usize> {
    if voice != 0 {
        client(cx, cx.cgs.currentVoiceClient)
    } else {
        selected_client(cx)
    }
}

/// the player's own client
fn own_client(cx: &CgState) -> Option<usize> {
    client(cx, cx.cg.snap().ps.clientNum)
}

/// The font CG_Text_* use for a scale (cg_draw.rs's)
fn font_of(cx: &CgState, scale: f32) -> &fontInfo_t {
    let mut font = &cx.cgDC.Assets.textFont;
    if scale <= cx.cv.cg_smallFont.value {
        font = &cx.cgDC.Assets.smallFont;
    } else if scale > cx.cv.cg_bigFont.value {
        font = &cx.cgDC.Assets.bigFont;
    }
    font
}

/// A NUL-terminated constant of menudef.h (a byte string) as a C string
fn vc(b: &[u8]) -> &CStr {
    CStr::from_bytes_with_nul(b).unwrap()
}

/// `buf + off` as a C string (an offset outside the buffer: empty)
fn suffix(buf: &[c_char], off: c_int) -> &CStr {
    cstr(usize::try_from(off).ok().and_then(|o| buf.get(o..)).unwrap_or(&[]))
}

pub fn CG_InitTeamChat(cx: Cx) {
    cx.teamChat1 = [0; 256];
    cx.teamChat2 = [0; 256];
    cx.systemChat = [0; 256];
}

pub fn CG_CheckOrderPending(cx: Cx) {
    if cx.cgs.gametype < GT_CTF {
        return;
    }
    if cx.cgs.orderPending != 0 {
        //clientInfo_t *ci = cgs.clientinfo + sortedTeamPlayers[cg_currentSelectedPlayer.integer];
        let mut p1: Option<&CStr> = None;
        let mut p2: Option<&CStr> = None;
        let mut b: Option<&CStr> = None;
        match cx.cgs.currentOrder {
            TEAMTASK_OFFENSE => {
                p1 = Some(vc(VOICECHAT_ONOFFENSE));
                p2 = Some(vc(VOICECHAT_OFFENSE));
                b = Some(c"+button7; wait; -button7");
            }
            TEAMTASK_DEFENSE => {
                p1 = Some(vc(VOICECHAT_ONDEFENSE));
                p2 = Some(vc(VOICECHAT_DEFEND));
                b = Some(c"+button8; wait; -button8");
            }
            TEAMTASK_PATROL => {
                p1 = Some(vc(VOICECHAT_ONPATROL));
                p2 = Some(vc(VOICECHAT_PATROL));
                b = Some(c"+button9; wait; -button9");
            }
            TEAMTASK_FOLLOW => {
                p1 = Some(vc(VOICECHAT_ONFOLLOW));
                p2 = Some(vc(VOICECHAT_FOLLOWME));
                b = Some(c"+button10; wait; -button10");
            }
            TEAMTASK_CAMP => {
                p1 = Some(vc(VOICECHAT_ONCAMPING));
                p2 = Some(vc(VOICECHAT_CAMP));
            }
            TEAMTASK_RETRIEVE => {
                p1 = Some(vc(VOICECHAT_ONGETFLAG));
                p2 = Some(vc(VOICECHAT_RETURNFLAG));
            }
            TEAMTASK_ESCORT => {
                p1 = Some(vc(VOICECHAT_ONFOLLOWCARRIER));
                p2 = Some(vc(VOICECHAT_FOLLOWFLAGCARRIER));
            }
            _ => {}
        }

        let selected = cx.cv.cg_currentSelectedPlayer.integer;
        if selected == cx.numSortedTeamPlayers {
            // to everyone
            // (p2 may be NULL here: glibc prints "(null)", see the module doc)
            trap_SendConsoleCommand(&va!(c"cmd vsay_team %s\n", p2.unwrap_or(c"(null)")));
        } else {
            let player = sortedTeamPlayer(cx, selected).unwrap_or(0);
            // for the player self
            if player == cx.cg.snap().ps.clientNum && p1.is_some() {
                trap_SendConsoleCommand(&va!(c"teamtask %i\n", cx.cgs.currentOrder));
                //trap_SendConsoleCommand(va("cmd say_team %s\n", p2));
                trap_SendConsoleCommand(&va!(c"cmd vsay_team %s\n", p1.unwrap()));
            } else if let Some(p2) = p2 {
                //trap_SendConsoleCommand(va("cmd say_team %s, %s\n", ci->name,p));
                trap_SendConsoleCommand(&va!(c"cmd vtell %d %s\n", player, p2));
            }
        }
        if let Some(b) = b {
            trap_SendConsoleCommand(b);
        }
        cx.cgs.orderPending = qfalse;
    }
}

fn CG_SetSelectedPlayerName(cx: Cx) {
    let selected = cx.cv.cg_currentSelectedPlayer.integer;
    if selected >= 0 && selected < cx.numSortedTeamPlayers {
        if let Some(n) = sortedTeamPlayer(cx, selected) {
            if let Some(ci) = client(cx, n) {
                trap_Cvar_Set(c"cg_selectedPlayerName", cstr(&cx.cgs.clientinfo[ci].name));
                trap_Cvar_Set(c"cg_selectedPlayer", &va!(c"%d", n));
                cx.cgs.currentOrder = cx.cgs.clientinfo[ci].teamTask;
            }
        }
    } else {
        trap_Cvar_Set(c"cg_selectedPlayerName", c"Everyone");
    }
}

pub fn CG_GetSelectedPlayer(cx: Cx) -> c_int {
    if cx.cv.cg_currentSelectedPlayer.integer < 0 || cx.cv.cg_currentSelectedPlayer.integer >= cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = 0;
    }
    cx.cv.cg_currentSelectedPlayer.integer
}

pub fn CG_SelectNextPlayer(cx: Cx) {
    CG_CheckOrderPending(cx);
    if cx.cv.cg_currentSelectedPlayer.integer >= 0 && cx.cv.cg_currentSelectedPlayer.integer < cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = cx.cv.cg_currentSelectedPlayer.integer.wrapping_add(1);
    } else {
        cx.cv.cg_currentSelectedPlayer.integer = 0;
    }
    CG_SetSelectedPlayerName(cx);
}

pub fn CG_SelectPrevPlayer(cx: Cx) {
    CG_CheckOrderPending(cx);
    if cx.cv.cg_currentSelectedPlayer.integer > 0 && cx.cv.cg_currentSelectedPlayer.integer < cx.numSortedTeamPlayers {
        cx.cv.cg_currentSelectedPlayer.integer = cx.cv.cg_currentSelectedPlayer.integer.wrapping_sub(1);
    } else {
        cx.cv.cg_currentSelectedPlayer.integer = cx.numSortedTeamPlayers;
    }
    CG_SetSelectedPlayerName(cx);
}

fn CG_DrawPlayerArmorIcon(cx: Cx, rect: &rectDef_t, draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    if cx.cv.cg_drawStatus.integer == 0 {
        return;
    }

    if draw2D != 0 || (cx.cv.cg_draw3dIcons.integer == 0 && cx.cv.cg_drawIcons.integer != 0) {
        // bk001206 - parentheses
        let icon = cx.cgs.media.armorIcon;
        CG_DrawPic(cx, rect.x, rect.y + rect.h / 2.0 + 1.0, rect.w, rect.h, icon);
    } else if cx.cv.cg_draw3dIcons.integer != 0 {
        VectorClear(&mut angles);
        origin[0] = 90.0;
        origin[1] = 0.0;
        origin[2] = -10.0;
        angles[YAW] = ((cx.cg.time & 2047) * 360) as f32 / 2048.0;

        let model = cx.cgs.media.armorModel;
        CG_Draw3DModel(cx, rect.x, rect.y, rect.w, rect.h, model, 0, &origin, &angles);
    }
}

/// the number or the icon of a value draw
fn draw_value(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int, value: c_int) {
    if shader != 0 {
        trap_R_SetColor(Some(color));
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, shader);
        trap_R_SetColor(None);
    } else {
        let num = va!(c"%i", value);
        let value = CG_Text_Width(cx, &num, scale, 0);
        CG_Text_Paint(cx, rect.x + (rect.w - value as f32) / 2.0, rect.y + rect.h, scale, color, &num, 0.0, 0, textStyle);
    }
}

fn CG_DrawPlayerArmorValue(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    let value = cx.cg.snap().ps.stats[STAT_ARMOR as usize];
    draw_value(cx, rect, scale, color, shader, textStyle, value);
}

fn CG_DrawPlayerAmmoIcon(cx: Cx, rect: &rectDef_t, draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    let weapon = cx.cent(EntRef::Ent(cx.cg.snap().ps.clientNum as usize)).currentState.weapon;

    if draw2D != 0 || (cx.cv.cg_draw3dIcons.integer == 0 && cx.cv.cg_drawIcons.integer != 0) {
        // bk001206 - parentheses
        let icon: qhandle_t =
            cx.cg_weapons.get(cx.cg.predictedPlayerState.weapon as usize).map_or(0, |w| w.ammoIcon);
        if icon != 0 {
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, icon);
        }
    } else if cx.cv.cg_draw3dIcons.integer != 0 {
        let ammoModel = cx.cg_weapons.get(weapon as usize).map_or(0, |w| w.ammoModel);
        if weapon != 0 && ammoModel != 0 {
            VectorClear(&mut angles);
            origin[0] = 70.0;
            origin[1] = 0.0;
            origin[2] = 0.0;
            angles[YAW] = 90.0 + 20.0 * sin(cx.cg.time as f32 / 1000.0);
            CG_Draw3DModel(cx, rect.x, rect.y, rect.w, rect.h, ammoModel, 0, &origin, &angles);
        }
    }
}

fn CG_DrawPlayerAmmoValue(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    let weapon = cx.cent(EntRef::Ent(cx.cg.snap().ps.clientNum as usize)).currentState.weapon;

    if weapon != 0 {
        if let Some(&value) = cx.cg.snap().ps.ammo.get(weapon as usize) {
            if value > -1 {
                draw_value(cx, rect, scale, color, shader, textStyle, value);
            }
        }
    }
}

fn CG_DrawPlayerHead(cx: Cx, rect: &rectDef_t, _draw2D: qboolean) {
    let mut angles: vec3_t = [0.0; 3];
    let size: f32;
    let stretch: f32;
    let mut frac: f32;
    let mut x: f32 = rect.x;

    VectorClear(&mut angles);

    // in float, as 1.32's cgame.qvm computes it: see CG_DrawStatusBarHead
    if cx.cg.damageTime != 0.0 && (cx.cg.time as f32 - cx.cg.damageTime) < DAMAGE_TIME as f32 {
        frac = (cx.cg.time as f32 - cx.cg.damageTime) / DAMAGE_TIME as f32;
        size = rect.w * 1.25 * (1.5 - frac * 0.5);

        stretch = size - rect.w * 1.25;
        // kick in the direction of damage
        x -= stretch * 0.5 + cx.cg.damageX * stretch * 0.5;

        cx.cg.headStartYaw = 180.0 + cx.cg.damageX * 45.0;

        cx.cg.headEndYaw = 180.0 + 20.0 * cos(crandom() * M_PI as f32);
        cx.cg.headEndPitch = 5.0 * cos(crandom() * M_PI as f32);

        cx.cg.headStartTime = cx.cg.time;
        cx.cg.headEndTime = c_ftoi(cx.cg.time.wrapping_add(100) as f32 + random() * 2000.0);
    } else {
        if cx.cg.time >= cx.cg.headEndTime {
            // select a new head angle
            cx.cg.headStartYaw = cx.cg.headEndYaw;
            cx.cg.headStartPitch = cx.cg.headEndPitch;
            cx.cg.headStartTime = cx.cg.headEndTime;
            cx.cg.headEndTime = c_ftoi(cx.cg.time.wrapping_add(100) as f32 + random() * 2000.0);

            cx.cg.headEndYaw = 180.0 + 20.0 * cos(crandom() * M_PI as f32);
            cx.cg.headEndPitch = 5.0 * cos(crandom() * M_PI as f32);
        }

        size = rect.w * 1.25;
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

    let clientNum = cx.cg.snap().ps.clientNum;
    CG_DrawHead(cx, x, rect.y, rect.w, rect.h, clientNum, &angles);
}

fn CG_DrawSelectedPlayerHealth(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    if let Some(ci) = selected_client(cx) {
        let health = cx.cgs.clientinfo[ci].health;
        draw_value(cx, rect, scale, color, shader, textStyle, health);
    }
}

fn CG_DrawSelectedPlayerArmor(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    if let Some(ci) = selected_client(cx) {
        let armor = cx.cgs.clientinfo[ci].armor;
        if armor > 0 {
            draw_value(cx, rect, scale, color, shader, textStyle, armor);
        }
    }
}

pub fn CG_StatusHandle(cx: Cx, task: c_int) -> qhandle_t {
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

fn CG_DrawSelectedPlayerStatus(cx: Cx, rect: &rectDef_t) {
    if let Some(ci) = selected_client(cx) {
        let h: qhandle_t;
        if cx.cgs.orderPending != 0 {
            // blink the icon
            if cx.cg.time > cx.cgs.orderTime.wrapping_sub(2500) && (cx.cg.time >> 9) & 1 != 0 {
                return;
            }
            h = CG_StatusHandle(cx, cx.cgs.currentOrder);
        } else {
            h = CG_StatusHandle(cx, cx.cgs.clientinfo[ci].teamTask);
        }
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, h);
    }
}

fn CG_DrawPlayerStatus(cx: Cx, rect: &rectDef_t) {
    if let Some(ci) = own_client(cx) {
        let h = CG_StatusHandle(cx, cx.cgs.clientinfo[ci].teamTask);
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, h);
    }
}

fn CG_DrawSelectedPlayerName(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, voice: qboolean, textStyle: c_int) {
    if let Some(ci) = selected_or_voice(cx, voice) {
        let name = cx.cgs.clientinfo[ci].name;
        CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, cstr(&name), 0.0, 0, textStyle);
    }
}

/// the location name of a client, "unknown" if it has none
fn location_of(cx: Cx, ci: usize) -> CString {
    let p = CG_ConfigString(cx, CS_LOCATIONS.wrapping_add(cx.cgs.clientinfo[ci].location));
    if p.as_bytes().is_empty() {
        CString::from(c"unknown")
    } else {
        p
    }
}

fn CG_DrawSelectedPlayerLocation(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if let Some(ci) = selected_client(cx) {
        let p = location_of(cx, ci);
        CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &p, 0.0, 0, textStyle);
    }
}

fn CG_DrawPlayerLocation(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if let Some(ci) = own_client(cx) {
        let p = location_of(cx, ci);
        CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &p, 0.0, 0, textStyle);
    }
}

fn CG_DrawSelectedPlayerWeapon(cx: Cx, rect: &rectDef_t) {
    if let Some(ci) = selected_client(cx) {
        let curWeapon = cx.cgs.clientinfo[ci].curWeapon;
        let icon = usize::try_from(curWeapon).ok().and_then(|w| cx.cg_weapons.get(w)).map_or(0, |w| w.weaponIcon);
        if icon != 0 {
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, icon);
        } else {
            let deferShader = cx.cgs.media.deferShader;
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, deferShader);
        }
    }
}

fn CG_DrawPlayerScore(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    let value = cx.cg.snap().ps.persistant[PERS_SCORE as usize];
    draw_value(cx, rect, scale, color, shader, textStyle, value);
}

fn CG_DrawPlayerItem(cx: Cx, rect: &rectDef_t, _scale: f32, _draw2D: qboolean) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    let value = cx.cg.snap().ps.stats[STAT_HOLDABLE_ITEM as usize];
    if value != 0 {
        CG_RegisterItemVisuals(cx, value);

        let item = cx.cg_items[value as usize];
        if qtrue != 0 {
            CG_RegisterItemVisuals(cx, value);
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, item.icon);
        } else {
            VectorClear(&mut angles);
            origin[0] = 90.0;
            origin[1] = 0.0;
            origin[2] = -10.0;
            angles[YAW] = ((cx.cg.time & 2047) * 360) as f32 / 2048.0;
            CG_Draw3DModel(cx, rect.x, rect.y, rect.w, rect.h, item.models[0], 0, &origin, &angles);
        }
    }
}

fn CG_DrawSelectedPlayerPowerup(cx: Cx, rect: &rectDef_t, _draw2D: qboolean) {
    if let Some(ci) = selected_client(cx) {
        let mut x = rect.x;
        let mut y = rect.y;
        let powerups = cx.cgs.clientinfo[ci].powerups;

        for j in 0..PW_NUM_POWERUPS {
            if powerups & (1 << j) != 0 {
                if let Some(item) = BG_FindItemForPowerup(j) {
                    let icon = trap_R_RegisterShader(bg_itemlist[item].icon.unwrap_or(c""));
                    CG_DrawPic(cx, x, y, rect.w, rect.h, icon);
                    x += 3.0;
                    y += 3.0;
                    let _ = (x, y);
                    return;
                }
            }
        }
    }
}

fn CG_DrawSelectedPlayerHead(cx: Cx, rect: &rectDef_t, _draw2D: qboolean, voice: qboolean) {
    let mut origin: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    if let Some(ci) = selected_or_voice(cx, voice) {
        let ci = cx.cgs.clientinfo[ci];
        if cx.cv.cg_draw3dIcons.integer != 0 {
            let cm: clipHandle_t = ci.headModel;
            if cm == 0 {
                return;
            }

            // offset the origin y and z to center the head
            trap_R_ModelBounds(cm, &mut mins, &mut maxs);

            origin[2] = -0.5 * (mins[2] + maxs[2]);
            origin[1] = 0.5 * (mins[1] + maxs[1]);

            // calculate distance so the head nearly fills the box
            // assume heads are taller than wide
            let len = 0.7 * (maxs[2] - mins[2]);
            origin[0] = len / 0.268; // len / tan( fov/2 )

            // allow per-model tweaking
            let o = origin;
            VectorAdd(&o, &ci.headOffset, &mut origin);

            angles[PITCH] = 0.0;
            angles[YAW] = 180.0;
            angles[ROLL] = 0.0;

            CG_Draw3DModel(cx, rect.x, rect.y, rect.w, rect.h, ci.headModel, ci.headSkin, &origin, &angles);
        } else if cx.cv.cg_drawIcons.integer != 0 {
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, ci.modelIcon);
        }

        // if they are deferred, draw a cross out
        if ci.deferred != 0 {
            let deferShader = cx.cgs.media.deferShader;
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, deferShader);
        }
    }
}

fn CG_DrawPlayerHealth(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, shader: qhandle_t, textStyle: c_int) {
    let value = cx.cg.snap().ps.stats[STAT_HEALTH as usize];
    draw_value(cx, rect, scale, color, shader, textStyle, value);
}

/// the score of a team, right aligned ("-" if it is not present)
fn draw_team_score(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int, score: c_int) {
    let num = if score == SCORE_NOT_PRESENT { CString::from(c"-") } else { va!(c"%i", score) };
    let value = CG_Text_Width(cx, &num, scale, 0);
    CG_Text_Paint(cx, rect.x + rect.w - value as f32, rect.y + rect.h, scale, color, &num, 0.0, 0, textStyle);
}

fn CG_DrawRedScore(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    let score = cx.cgs.scores1;
    draw_team_score(cx, rect, scale, color, textStyle, score);
}

fn CG_DrawBlueScore(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    let score = cx.cgs.scores2;
    draw_team_score(cx, rect, scale, color, textStyle, score);
}

// FIXME: team name support
fn CG_DrawRedName(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let name = cstr(&cx.cv.cg_redTeamName.string).to_owned();
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &name, 0.0, 0, textStyle);
}

fn CG_DrawBlueName(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    let name = cstr(&cx.cv.cg_blueTeamName.string).to_owned();
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &name, 0.0, 0, textStyle);
}

/// the first client of `team` that has the powerup
fn flag_carrier(cx: &CgState, team: c_int, powerup: powerup_t) -> Option<usize> {
    (0..cx.cgs.maxclients).filter_map(|i| client(cx, i)).find(|&i| {
        let ci = &cx.cgs.clientinfo[i];
        ci.infoValid != 0 && ci.team == team && ci.powerups & (1 << powerup) != 0
    })
}

fn CG_DrawBlueFlagName(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if let Some(i) = flag_carrier(cx, TEAM_RED, PW_BLUEFLAG) {
        let name = cx.cgs.clientinfo[i].name;
        CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, cstr(&name), 0.0, 0, textStyle);
    }
}

fn CG_DrawBlueFlagStatus(cx: Cx, rect: &rectDef_t, shader: qhandle_t) {
    if cx.cgs.gametype != GT_CTF && cx.cgs.gametype != GT_1FCTF {
        if cx.cgs.gametype == GT_HARVESTER {
            let color: vec4_t = [0.0, 0.0, 1.0, 1.0];
            trap_R_SetColor(Some(&color));
            let icon = cx.cgs.media.blueCubeIcon;
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, icon);
            trap_R_SetColor(None);
        }
        return;
    }
    if shader != 0 {
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, shader);
    } else {
        let item = BG_FindItemForPowerup(PW_BLUEFLAG);
        if item.is_some() {
            let color: vec4_t = [0.0, 0.0, 1.0, 1.0];
            trap_R_SetColor(Some(&color));
            let flag = if cx.cgs.blueflag >= 0 && cx.cgs.blueflag <= 2 {
                cx.cgs.media.flagShaders[cx.cgs.blueflag as usize]
            } else {
                cx.cgs.media.flagShaders[0]
            };
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, flag);
            trap_R_SetColor(None);
        }
    }
}

fn CG_DrawBlueFlagHead(cx: Cx, rect: &rectDef_t) {
    if flag_carrier(cx, TEAM_RED, PW_BLUEFLAG).is_some() {
        let mut angles: vec3_t = [0.0; 3];
        VectorClear(&mut angles);
        angles[YAW] = 180.0 + 20.0 * sin(cx.cg.time as f32 / 650.0);
        CG_DrawHead(cx, rect.x, rect.y, rect.w, rect.h, 0, &angles);
    }
}

fn CG_DrawRedFlagName(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, textStyle: c_int) {
    if let Some(i) = flag_carrier(cx, TEAM_BLUE, PW_REDFLAG) {
        let name = cx.cgs.clientinfo[i].name;
        CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, cstr(&name), 0.0, 0, textStyle);
    }
}

fn CG_DrawRedFlagStatus(cx: Cx, rect: &rectDef_t, shader: qhandle_t) {
    if cx.cgs.gametype != GT_CTF && cx.cgs.gametype != GT_1FCTF {
        if cx.cgs.gametype == GT_HARVESTER {
            let color: vec4_t = [1.0, 0.0, 0.0, 1.0];
            trap_R_SetColor(Some(&color));
            let icon = cx.cgs.media.redCubeIcon;
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, icon);
            trap_R_SetColor(None);
        }
        return;
    }
    if shader != 0 {
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, shader);
    } else {
        let item = BG_FindItemForPowerup(PW_REDFLAG);
        if item.is_some() {
            let color: vec4_t = [1.0, 0.0, 0.0, 1.0];
            trap_R_SetColor(Some(&color));
            let flag = if cx.cgs.redflag >= 0 && cx.cgs.redflag <= 2 {
                cx.cgs.media.flagShaders[cx.cgs.redflag as usize]
            } else {
                cx.cgs.media.flagShaders[0]
            };
            CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, flag);
            trap_R_SetColor(None);
        }
    }
}

fn CG_DrawRedFlagHead(cx: Cx, rect: &rectDef_t) {
    if flag_carrier(cx, TEAM_BLUE, PW_REDFLAG).is_some() {
        let mut angles: vec3_t = [0.0; 3];
        VectorClear(&mut angles);
        angles[YAW] = 180.0 + 20.0 * sin(cx.cg.time as f32 / 650.0);
        CG_DrawHead(cx, rect.x, rect.y, rect.w, rect.h, 0, &angles);
    }
}

fn CG_HarvesterSkulls(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, force2D: qboolean, textStyle: c_int) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let handle: qhandle_t;
    let mut value = cx.cg.snap().ps.generic1;

    if cx.cgs.gametype != GT_HARVESTER {
        return;
    }

    if value > 99 {
        value = 99;
    }

    let num = va!(c"%i", value);
    value = CG_Text_Width(cx, &num, scale, 0);
    CG_Text_Paint(cx, rect.x + (rect.w - value as f32), rect.y + rect.h, scale, color, &num, 0.0, 0, textStyle);

    if cx.cv.cg_drawIcons.integer != 0 {
        if force2D == 0 && cx.cv.cg_draw3dIcons.integer != 0 {
            VectorClear(&mut angles);
            origin[0] = 90.0;
            origin[1] = 0.0;
            origin[2] = -10.0;
            angles[YAW] = ((cx.cg.time & 2047) * 360) as f32 / 2048.0;
            if cx.cg.snap().ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
                handle = cx.cgs.media.redCubeModel;
            } else {
                handle = cx.cgs.media.blueCubeModel;
            }
            CG_Draw3DModel(cx, rect.x, rect.y, 35.0, 35.0, handle, 0, &origin, &angles);
        } else {
            if cx.cg.snap().ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
                handle = cx.cgs.media.redCubeIcon;
            } else {
                handle = cx.cgs.media.blueCubeIcon;
            }
            CG_DrawPic(cx, rect.x + 3.0, rect.y + 16.0, 20.0, 20.0, handle);
        }
    }
}

fn CG_OneFlagStatus(cx: Cx, rect: &rectDef_t) {
    if cx.cgs.gametype != GT_1FCTF {
        return;
    } else {
        let item = BG_FindItemForPowerup(PW_NEUTRALFLAG);
        if item.is_some() {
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
                let flag = cx.cgs.media.flagShaders[index];
                CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, flag);
            }
        }
    }
}

fn CG_DrawCTFPowerUp(cx: Cx, rect: &rectDef_t) {
    if cx.cgs.gametype < GT_CTF {
        return;
    }
    let value = cx.cg.snap().ps.stats[STAT_PERSISTANT_POWERUP as usize];
    if value != 0 {
        CG_RegisterItemVisuals(cx, value);
        let icon = cx.cg_items[value as usize].icon;
        CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, icon);
    }
}

fn CG_DrawTeamColor(cx: Cx, rect: &rectDef_t, color: &vec4_t) {
    let team = cx.cg.snap().ps.persistant[PERS_TEAM as usize];
    CG_DrawTeamBackground(cx, c_ftoi(rect.x), c_ftoi(rect.y), c_ftoi(rect.w), c_ftoi(rect.h), color[3], team);
}

fn CG_DrawAreaPowerUp(cx: Cx, rect: &rectDef_t, align: c_int, special: f32, scale: f32, color: &vec4_t) {
    let mut sorted = [0 as c_int; MAX_POWERUPS as usize];
    let mut sortedTime = [0 as c_int; MAX_POWERUPS as usize];
    let mut active: c_int;
    let mut t: c_int;
    let mut f: f32;
    let mut r2 = rectDef_t { x: rect.x, y: rect.y, w: rect.w, h: rect.h };

    // the C's `inc` pointed at r2.y or r2.x
    let vertical = align == HUD_VERTICAL;

    if cx.cg.snap().ps.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }
    let powerups = cx.cg.snap().ps.powerups;

    // sort the list by time remaining
    active = 0;
    for i in 0..MAX_POWERUPS {
        if powerups[i as usize] == 0 {
            continue;
        }
        t = powerups[i as usize].wrapping_sub(cx.cg.time);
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

        if let Some(item) = item {
            t = powerups[sorted[i as usize] as usize];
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

            let icon = trap_R_RegisterShader(bg_itemlist[item].icon.unwrap_or(c""));
            CG_DrawPic(cx, r2.x, r2.y, r2.w * 0.75, r2.h, icon);

            let num = va!(c"%i", sortedTime[i as usize] / 1000);
            CG_Text_Paint(cx, r2.x + r2.w * 0.75 + 3.0, r2.y + r2.h, scale, color, &num, 0.0, 0, 0);
            if vertical {
                r2.y += r2.w + special;
            } else {
                r2.x += r2.w + special;
            }
        }
    }
    trap_R_SetColor(None);
}

pub fn CG_GetValue(cx: Cx, ownerDraw: c_int) -> f32 {
    let weapon = cx.cent(EntRef::Ent(cx.cg.snap().ps.clientNum as usize)).currentState.weapon;

    match ownerDraw {
        CG_SELECTEDPLAYER_ARMOR => {
            if let Some(ci) = selected_client(cx) {
                return cx.cgs.clientinfo[ci].armor as f32;
            }
        }
        CG_SELECTEDPLAYER_HEALTH => {
            if let Some(ci) = selected_client(cx) {
                return cx.cgs.clientinfo[ci].health as f32;
            }
        }
        CG_PLAYER_ARMOR_VALUE => {
            return cx.cg.snap().ps.stats[STAT_ARMOR as usize] as f32;
        }
        CG_PLAYER_AMMO_VALUE => {
            if weapon != 0 {
                if let Some(&ammo) = cx.cg.snap().ps.ammo.get(weapon as usize) {
                    return ammo as f32;
                }
            }
        }
        CG_PLAYER_SCORE => {
            return cx.cg.snap().ps.persistant[PERS_SCORE as usize] as f32;
        }
        CG_PLAYER_HEALTH => {
            return cx.cg.snap().ps.stats[STAT_HEALTH as usize] as f32;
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

/// CG_GetValue as ui_shared's display context or pmove calls it: the state from [`enter_reentrant`]
#[allow(unsafe_code)]
pub unsafe fn CG_GetValue_cb(ownerDraw: c_int) -> f32 {
    // SAFETY: a display-context callback (see enter_reentrant)
    unsafe { CG_GetValue(enter_reentrant(), ownerDraw) }
}

pub fn CG_OtherTeamHasFlag(cx: Cx) -> qboolean {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        let team = cx.cg.snap().ps.persistant[PERS_TEAM as usize];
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

pub fn CG_YourTeamHasFlag(cx: Cx) -> qboolean {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        let team = cx.cg.snap().ps.persistant[PERS_TEAM as usize];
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
pub fn CG_OwnerDrawVisible(cx: Cx, flags: c_int) -> qboolean {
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
        if cx.cg.snap().ps.stats[STAT_HEALTH as usize] < 25 {
            return qtrue;
        }
    }

    if flags & CG_SHOW_HEALTHOK != 0 {
        if cx.cg.snap().ps.stats[STAT_HEALTH as usize] >= 25 {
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
        if cx.cg.snap().ps.powerups[PW_REDFLAG as usize] != 0
            || cx.cg.snap().ps.powerups[PW_BLUEFLAG as usize] != 0
            || cx.cg.snap().ps.powerups[PW_NEUTRALFLAG as usize] != 0
        {
            return qtrue;
        }
    }
    qfalse
}

/// CG_OwnerDrawVisible as ui_shared's display context or pmove calls it: the state from [`enter_reentrant`]
#[allow(unsafe_code)]
pub unsafe fn CG_OwnerDrawVisible_cb(flags: c_int) -> qboolean {
    // SAFETY: a display-context callback (see enter_reentrant)
    unsafe { CG_OwnerDrawVisible(enter_reentrant(), flags) }
}

fn CG_DrawPlayerHasFlag(cx: Cx, rect: &rectDef_t, force2D: qboolean) {
    let adj: c_int = if force2D != 0 { 0 } else { 2 };
    let adj_f = adj as f32;
    let team = if cx.cg.predictedPlayerState.powerups[PW_REDFLAG as usize] != 0 {
        TEAM_RED
    } else if cx.cg.predictedPlayerState.powerups[PW_BLUEFLAG as usize] != 0 {
        TEAM_BLUE
    } else if cx.cg.predictedPlayerState.powerups[PW_NEUTRALFLAG as usize] != 0 {
        TEAM_FREE
    } else {
        return;
    };
    CG_DrawFlagModel(cx, rect.x + adj_f, rect.y + adj_f, rect.w - adj_f, rect.h - adj_f, team, force2D);
}

fn CG_DrawAreaSystemChat(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t) {
    let text = cstr(&cx.systemChat).to_owned();
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &text, 0.0, 0, 0);
}

fn CG_DrawAreaTeamChat(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t) {
    let text = cstr(&cx.teamChat1).to_owned();
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &text, 0.0, 0, 0);
}

fn CG_DrawAreaChat(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t) {
    let text = cstr(&cx.teamChat2).to_owned();
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &text, 0.0, 0, 0);
}

pub fn CG_GetKillerText(cx: Cx) -> CString {
    let mut s = CString::default();
    if cx.cg.killerName[0] != 0 {
        s = va!(c"Fragged by %s", cstr(&cx.cg.killerName));
    }
    s
}

fn CG_DrawKiller(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    // fragged by ... line
    if cx.cg.killerName[0] != 0 {
        let x: c_int = c_ftoi(rect.x + rect.w / 2.0);
        let text = CG_GetKillerText(cx);
        let width = CG_Text_Width(cx, &text, scale, 0);
        CG_Text_Paint(cx, x.wrapping_sub(width / 2) as f32, rect.y + rect.h, scale, color, &text, 0.0, 0, textStyle);
    }
}

fn CG_DrawCapFragLimit(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    let limit = if cx.cgs.gametype >= GT_CTF { cx.cgs.capturelimit } else { cx.cgs.fraglimit };
    CG_Text_Paint(cx, rect.x, rect.y, scale, color, &va!(c"%2i", limit), 0.0, 0, textStyle);
}

fn CG_Draw1stPlace(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    if cx.cgs.scores1 != SCORE_NOT_PRESENT {
        let text = va!(c"%2i", cx.cgs.scores1);
        CG_Text_Paint(cx, rect.x, rect.y, scale, color, &text, 0.0, 0, textStyle);
    }
}

fn CG_Draw2ndPlace(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    if cx.cgs.scores2 != SCORE_NOT_PRESENT {
        let text = va!(c"%2i", cx.cgs.scores2);
        CG_Text_Paint(cx, rect.x, rect.y, scale, color, &text, 0.0, 0, textStyle);
    }
}

pub fn CG_GetGameStatusText(cx: Cx) -> CString {
    let mut s = CString::default();
    if cx.cgs.gametype < GT_TEAM {
        if cx.cg.snap().ps.persistant[PERS_TEAM as usize] != TEAM_SPECTATOR {
            let rank = cx.cg.snap().ps.persistant[PERS_RANK as usize].wrapping_add(1);
            let place = CG_PlaceString(cx, rank);
            s = va!(c"%s place with %i", &place, cx.cg.snap().ps.persistant[PERS_SCORE as usize]);
        }
    } else {
        if cx.cg.teamScores[0] == cx.cg.teamScores[1] {
            s = va!(c"Teams are tied at %i", cx.cg.teamScores[0]);
        } else if cx.cg.teamScores[0] >= cx.cg.teamScores[1] {
            s = va!(c"Red leads Blue, %i to %i", cx.cg.teamScores[0], cx.cg.teamScores[1]);
        } else {
            s = va!(c"Blue leads Red, %i to %i", cx.cg.teamScores[1], cx.cg.teamScores[0]);
        }
    }
    s
}

fn CG_DrawGameStatus(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    let text = CG_GetGameStatusText(cx);
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, &text, 0.0, 0, textStyle);
}

pub fn CG_GameTypeString(cx: Cx) -> &'static CStr {
    if cx.cgs.gametype == GT_FFA {
        return c"Free For All";
    } else if cx.cgs.gametype == GT_TEAM {
        return c"Team Deathmatch";
    } else if cx.cgs.gametype == GT_CTF {
        return c"Capture the Flag";
    } else if cx.cgs.gametype == GT_1FCTF {
        return c"One Flag CTF";
    } else if cx.cgs.gametype == GT_OBELISK {
        return c"Overload";
    } else if cx.cgs.gametype == GT_HARVESTER {
        return c"Harvester";
    }
    c""
}

fn CG_DrawGameType(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t, textStyle: c_int) {
    let text = CG_GameTypeString(cx);
    CG_Text_Paint(cx, rect.x, rect.y + rect.h, scale, color, text, 0.0, 0, textStyle);
}

fn CG_Text_Paint_Limit(
    cx: Cx,
    maxX: &mut f32,
    mut x: f32,
    y: f32,
    scale: f32,
    color: &vec4_t,
    text: &CStr,
    adjust: f32,
    limit: c_int,
) {
    // TTimo: FIXME
    //    const unsigned char *s = text; // bk001206 - unsigned
    let s = chars(text);
    let max: f32 = *maxX;
    let useScale: f32 = scale * font_of(cx, scale).glyphScale;
    trap_R_SetColor(Some(color));
    let mut len = s.len() as c_int;
    if limit > 0 && len > limit {
        len = limit;
    }
    let mut count: c_int = 0;
    let mut i = 0;
    while i < s.len() && count < len {
        if Q_IsColorString(&s[i..]) {
            let mut newColor: vec4_t = g_color_table[ColorIndex(s[i + 1] as c_int) as usize];
            newColor[3] = color[3];
            trap_R_SetColor(Some(&newColor));
            i += 2;
            continue;
        } else {
            // the char as unsigned (see the module doc)
            let glyph = font_of(cx, scale).glyphs[s[i] as u8 as usize];
            let yadj: f32 = useScale * glyph.top as f32;
            let rest = CStr::from_bytes_until_nul(&text.to_bytes_with_nul()[i..]).unwrap_or(c"");
            if CG_Text_Width(cx, rest, useScale, 1) as f32 + x > max {
                *maxX = 0.0;
                break;
            }
            CG_Text_PaintChar(
                cx,
                x,
                y - yadj,
                glyph.imageWidth as f32,
                glyph.imageHeight as f32,
                useScale,
                glyph.s,
                glyph.t,
                glyph.s2,
                glyph.t2,
                glyph.glyph,
            );
            x += (glyph.xSkip as f32 * useScale) + adjust;
            *maxX = x;
            count += 1;
            i += 1;
        }
    }
    trap_R_SetColor(None);
}

const PIC_WIDTH: c_int = 12;

pub fn CG_DrawNewTeamInfo(
    cx: Cx,
    rect: &rectDef_t,
    _text_x: f32,
    text_y: f32,
    scale: f32,
    color: &vec4_t,
    _shader: qhandle_t,
) {
    let mut xx: c_int;
    let mut y: f32;
    let mut len: c_int;
    let count: c_int;
    let mut hcolor: vec4_t = [0.0; 4];
    let mut pwidth: f32;
    let mut lwidth: f32;
    let mut maxx: f32;
    let mut leftOver: f32;
    let mut h: qhandle_t;

    // max player name width
    pwidth = 0.0;
    count = if cx.numSortedTeamPlayers > 8 { 8 } else { cx.numSortedTeamPlayers };
    for i in 0..count {
        let Some(ci) = sortedTeamPlayer(cx, i).and_then(|n| client(cx, n)) else { continue };
        let ci = cx.cgs.clientinfo[ci];
        if ci.infoValid != 0 && ci.team == cx.cg.snap().ps.persistant[PERS_TEAM as usize] {
            len = CG_Text_Width(cx, cstr(&ci.name), scale, 0);
            if len as f32 > pwidth {
                pwidth = len as f32;
            }
        }
    }

    // max location name width
    lwidth = 0.0;
    for i in 1..MAX_LOCATIONS {
        let p = CG_ConfigString(cx, CS_LOCATIONS + i);
        if !p.as_bytes().is_empty() {
            len = CG_Text_Width(cx, &p, scale, 0);
            if len as f32 > lwidth {
                lwidth = len as f32;
            }
        }
    }
    let _ = (pwidth, lwidth);

    y = rect.y;

    for i in 0..count {
        let Some(ci) = sortedTeamPlayer(cx, i).and_then(|n| client(cx, n)) else { continue };
        let ci = cx.cgs.clientinfo[ci];
        if ci.infoValid != 0 && ci.team == cx.cg.snap().ps.persistant[PERS_TEAM as usize] {
            xx = c_ftoi(rect.x + 1.0);
            for j in 0..=PW_NUM_POWERUPS {
                if ci.powerups & (1 << j) != 0 {
                    if let Some(item) = BG_FindItemForPowerup(j) {
                        let icon = trap_R_RegisterShader(bg_itemlist[item].icon.unwrap_or(c""));
                        CG_DrawPic(cx, xx as f32, y, PIC_WIDTH as f32, PIC_WIDTH as f32, icon);
                        xx = xx.wrapping_add(PIC_WIDTH);
                    }
                }
            }

            // FIXME: max of 3 powerups shown properly
            xx = c_ftoi(rect.x + (PIC_WIDTH * 3) as f32 + 2.0);

            CG_GetColorForHealth(ci.health, ci.armor, &mut hcolor);
            trap_R_SetColor(Some(&hcolor));
            let heart = cx.cgs.media.heartShader;
            CG_DrawPic(cx, xx as f32, y + 1.0, (PIC_WIDTH - 2) as f32, (PIC_WIDTH - 2) as f32, heart);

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
                h = CG_StatusHandle(cx, ci.teamTask);
            }

            if h != 0 {
                CG_DrawPic(cx, xx as f32, y, PIC_WIDTH as f32, PIC_WIDTH as f32, h);
            }

            xx = xx.wrapping_add(PIC_WIDTH + 1);

            leftOver = rect.w - xx as f32;
            maxx = xx as f32 + leftOver / 3.0;

            CG_Text_Paint_Limit(cx, &mut maxx, xx as f32, y + text_y, scale, color, cstr(&ci.name), 0.0, 0);

            let mut p = CG_ConfigString(cx, CS_LOCATIONS.wrapping_add(ci.location));
            if p.as_bytes().is_empty() {
                p = CString::from(c"unknown");
            }

            xx = c_ftoi(xx as f32 + (leftOver / 3.0 + 2.0));
            maxx = rect.w - 4.0;

            CG_Text_Paint_Limit(cx, &mut maxx, xx as f32, y + text_y, scale, color, &p, 0.0, 0);
            y += text_y + 2.0;
            if y + text_y + 2.0 > rect.y + rect.h {
                break;
            }
        }
    }
}

pub fn CG_DrawTeamSpectators(cx: Cx, rect: &rectDef_t, scale: f32, color: &vec4_t, _shader: qhandle_t) {
    if cx.cg.spectatorLen != 0 {
        let mut maxX: f32;

        if cx.cg.spectatorWidth == -1.0 {
            cx.cg.spectatorWidth = 0.0;
            cx.cg.spectatorPaintX = c_ftoi(rect.x + 1.0);
            cx.cg.spectatorPaintX2 = -1;
        }

        if cx.cg.spectatorOffset > cx.cg.spectatorLen {
            cx.cg.spectatorOffset = 0;
            cx.cg.spectatorPaintX = c_ftoi(rect.x + 1.0);
            cx.cg.spectatorPaintX2 = -1;
        }

        // (the list does not change in here)
        let list = cx.cg.spectatorList;

        if cx.cg.time > cx.cg.spectatorTime {
            cx.cg.spectatorTime = cx.cg.time.wrapping_add(10);
            if cx.cg.spectatorPaintX as f32 <= rect.x + 2.0 {
                if cx.cg.spectatorOffset < cx.cg.spectatorLen {
                    let width = CG_Text_Width(cx, suffix(&list, cx.cg.spectatorOffset), scale, 1);
                    cx.cg.spectatorPaintX = cx.cg.spectatorPaintX.wrapping_add(width.wrapping_sub(1));
                    cx.cg.spectatorOffset = cx.cg.spectatorOffset.wrapping_add(1);
                } else {
                    cx.cg.spectatorOffset = 0;
                    if cx.cg.spectatorPaintX2 >= 0 {
                        cx.cg.spectatorPaintX = cx.cg.spectatorPaintX2;
                    } else {
                        cx.cg.spectatorPaintX = c_ftoi(rect.x + rect.w - 2.0);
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

        maxX = rect.x + rect.w - 2.0;
        let paintX = cx.cg.spectatorPaintX as f32;
        let offset = cx.cg.spectatorOffset;
        CG_Text_Paint_Limit(
            cx,
            &mut maxX,
            paintX,
            rect.y + rect.h - 3.0,
            scale,
            color,
            suffix(&list, offset),
            0.0,
            0,
        );
        if cx.cg.spectatorPaintX2 >= 0 {
            let mut maxX2: f32 = rect.x + rect.w - 2.0;
            let paintX2 = cx.cg.spectatorPaintX2 as f32;
            CG_Text_Paint_Limit(
                cx,
                &mut maxX2,
                paintX2,
                rect.y + rect.h - 3.0,
                scale,
                color,
                suffix(&list, 0),
                0.0,
                offset,
            );
        }
        if cx.cg.spectatorOffset != 0 && maxX > 0.0 {
            // if we have an offset ( we are skipping the first part of the string ) and we fit the string
            if cx.cg.spectatorPaintX2 == -1 {
                cx.cg.spectatorPaintX2 = c_ftoi(rect.x + rect.w - 2.0);
            }
        } else {
            cx.cg.spectatorPaintX2 = -1;
        }
    }
}

pub fn CG_DrawMedal(cx: Cx, ownerDraw: c_int, rect: &rectDef_t, scale: f32, color: &mut vec4_t, shader: qhandle_t) {
    // (an out of range selectedScore draws a medal of 0, see the module doc)
    let score: Option<score_t> =
        usize::try_from(cx.cg.selectedScore).ok().and_then(|n| cx.cg.scores.get(n)).copied();
    let mut value: f32 = 0.0;
    let mut text: Option<CString> = None;
    color[3] = 0.25;

    if let Some(score) = score {
        match ownerDraw {
            CG_ACCURACY => {
                value = score.accuracy as f32;
            }
            CG_ASSISTS => {
                value = score.assistCount as f32;
            }
            CG_DEFEND => {
                value = score.defendCount as f32;
            }
            CG_EXCELLENT => {
                value = score.excellentCount as f32;
            }
            CG_IMPRESSIVE => {
                value = score.impressiveCount as f32;
            }
            CG_PERFECT => {
                // an int, as the port had it (q3types' qboolean is unsigned)
                value = score.perfect as c_int as f32;
            }
            CG_GAUNTLET => {
                value = score.guantletCount as f32;
            }
            CG_CAPTURES => {
                value = score.captures as f32;
            }
            _ => {}
        }
    }

    if value > 0.0 {
        if ownerDraw != CG_PERFECT {
            if ownerDraw == CG_ACCURACY {
                text = Some(va!(c"%i%%", c_ftoi(value)));
                if value > 50.0 {
                    color[3] = 1.0;
                }
            } else {
                text = Some(va!(c"%i", c_ftoi(value)));
                color[3] = 1.0;
            }
        } else {
            if value != 0.0 {
                color[3] = 1.0;
            }
            text = Some(CString::from(c"Wow"));
        }
    }

    trap_R_SetColor(Some(color));
    CG_DrawPic(cx, rect.x, rect.y, rect.w, rect.h, shader);

    if let Some(text) = text {
        color[3] = 1.0;
        value = CG_Text_Width(cx, &text, scale, 0) as f32;
        CG_Text_Paint(cx, rect.x + (rect.w - value) / 2.0, rect.y + rect.h + 10.0, scale, color, &text, 0.0, 0, 0);
    }
    trap_R_SetColor(None);
}

//
pub fn CG_OwnerDraw(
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
    color: &mut vec4_t,
    shader: qhandle_t,
    textStyle: c_int,
) {
    if cx.cv.cg_drawStatus.integer == 0 {
        return;
    }

    //if (ownerDrawFlags != 0 && !CG_OwnerDrawVisible(ownerDrawFlags)) {
    //	return;
    //}

    let rect = &rectDef_t { x, y, w, h };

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

/// CG_OwnerDraw as ui_shared's display context or pmove calls it: the state from [`enter_reentrant`]
#[allow(unsafe_code)]
pub unsafe fn CG_OwnerDraw_cb(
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
    // SAFETY: a display-context callback (see enter_reentrant); `color` points at the item's vec4_t
    unsafe {
        CG_OwnerDraw(
            enter_reentrant(),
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
            &mut *(color as *mut vec4_t),
            shader,
            textStyle,
        )
    }
}

#[allow(unsafe_code)]
pub fn CG_MouseEvent(cx: Cx, x: c_int, y: c_int) {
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

    // SAFETY: ui_shared's state is the C's globals, and only the module's entry points touch it
    let n = unsafe { Display_CursorType(cx.cgs.cursorX, cx.cgs.cursorY) };
    cx.cgs.activeCursor = 0;
    if n == CURSOR_ARROW {
        cx.cgs.activeCursor = cx.cgs.media.selectCursor;
    } else if n == CURSOR_SIZER {
        cx.cgs.activeCursor = cx.cgs.media.sizeCursor;
    }

    let captured = cx.cgs.capturedItem;
    let (cursorX, cursorY) = (cx.cgs.cursorX, cx.cgs.cursorY);
    // SAFETY: as above
    unsafe {
        if captured.is_some() {
            Display_MouseMove(captured, x, y);
        } else {
            Display_MouseMove(Idx::NONE, cursorX, cursorY);
        }
    }
}

/*
==================
CG_HideTeamMenus
==================

*/
#[allow(unsafe_code)]
pub fn CG_HideTeamMenu() {
    // SAFETY: ui_shared's state is the C's globals, and only the module's entry points touch it
    unsafe {
        Menus_CloseByName(c"teamMenu".as_ptr());
        Menus_CloseByName(c"getMenu".as_ptr());
    }
}

/*
==================
CG_EventHandling
==================
 type 0 - no event handling
      1 - team menu
      2 - hud editor

*/
pub fn CG_EventHandling(cx: Cx, type_: c_int) {
    cx.cgs.eventHandling = type_ as qboolean;
    if type_ == CGAME_EVENT_NONE as c_int {
        CG_HideTeamMenu();
    } else if type_ == CGAME_EVENT_TEAMMENU as c_int {
        //CG_ShowTeamMenu();
    } else if type_ == CGAME_EVENT_SCOREBOARD as c_int {
    }
}

#[allow(unsafe_code)]
pub fn CG_KeyEvent(cx: Cx, key: c_int, down: qboolean) {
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

    let (cursorX, cursorY) = (cx.cgs.cursorX, cx.cgs.cursorY);
    // SAFETY: ui_shared's state is the C's globals, and only the module's entry points touch it
    unsafe { Display_HandleKey(key, down, cursorX, cursorY) };

    if cx.cgs.capturedItem.is_some() {
        cx.cgs.capturedItem = Idx::NONE;
    } else {
        if key == K_MOUSE2 as c_int && down != 0 {
            // SAFETY: as above
            cx.cgs.capturedItem = unsafe { Display_CaptureItem(cursorX, cursorY) };
        }
    }
}

#[allow(unsafe_code)]
pub fn CG_ShowResponseHead(cx: Cx) {
    // SAFETY: ui_shared's state is the C's globals, and only the module's entry points touch it
    unsafe { Menus_OpenByName(c"voiceMenu".as_ptr()) };
    trap_Cvar_Set(c"cl_conXOffset", c"72");
    cx.cg.voiceTime = cx.cg.time;
}

pub fn CG_RunMenuScript(_args: *mut *mut c_char) {}

pub fn CG_GetTeamColor(cx: Cx, color: &mut vec4_t) {
    if cx.cg.snap().ps.persistant[PERS_TEAM as usize] == TEAM_RED {
        color[0] = 1.0;
        color[3] = 0.25;
        color[2] = 0.0;
        color[1] = color[2];
    } else if cx.cg.snap().ps.persistant[PERS_TEAM as usize] == TEAM_BLUE {
        color[1] = 0.0;
        color[0] = color[1];
        color[2] = 1.0;
        color[3] = 0.25;
    } else {
        color[2] = 0.0;
        color[0] = color[2];
        color[1] = 0.17;
        color[3] = 0.25;
    }
}

/// CG_GetTeamColor as ui_shared's display context or pmove calls it: the state from [`enter_reentrant`]
#[allow(unsafe_code)]
pub unsafe fn CG_GetTeamColor_cb(color: *mut vec4_t) {
    // SAFETY: a display-context callback (see enter_reentrant); `color` points at a vec4_t
    unsafe { CG_GetTeamColor(enter_reentrant(), &mut *color) }
}
