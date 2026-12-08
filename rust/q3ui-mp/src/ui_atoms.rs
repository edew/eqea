//! ui_atoms.c (missionpack): user interface building blocks and support
//! functions: Com_Error / Com_Printf for q_shared.c, the best scores of the
//! single player games (games/<map>_<gametype>.game), the ui's console
//! commands (UI_ConsoleCommand, postgame) and the 640x480 drawing helpers.
//!
//! Found in the C:
//! - Com_Error and Com_Printf format with vsprintf into a 1024-byte buffer:
//!   a longer message overruns it. Here the text stops at the buffer
//!   (vsnprintf), as rust/q3ui's.
//! - UI_CalcPostGameStats reads
//!   uiInfo.mapList[ui_currentMap.integer].timeToBeat[game] unchecked, with
//!   ui_currentMap a cvar and game the server's g_gametype: outside the
//!   arrays the C reads other memory; here that is a Com_Error.
//! - UI_ClearScores walks the engine's file list `count` names on, without
//!   looking at the end of its 4096-byte buffer: here the walk stops there.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[no_mangle]
pub static mut m_entersound: qboolean = 0; // after a frame, so caching won't disrupt the sound

// these are here so the functions in q_shared.c can link
// (#ifndef UI_HARD_LINKED; Rust calls them as q_shared_h's Com_Error ...)
mod variadics {
    use super::*;

    unsafe extern "C" fn com_error(_level: c_int, error: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), error, argptr);

        trap_Error(va(c!("%s"), text.as_ptr()));
    }
    q3shared::variadic!(Com_Error / 2 => com_error);

    unsafe extern "C" fn com_printf(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        trap_Print(va(c!("%s"), text.as_ptr()));
    }
    q3shared::variadic!(Com_Printf / 1 => com_printf);
}

#[no_mangle]
pub static mut newUI: qboolean = qfalse;

/*
=================
UI_ClampCvar
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ClampCvar(min: f32, max: f32, value: f32) -> f32 {
    if value < min {
        return min;
    }
    if value > max {
        return max;
    }
    value
}

/*
=================
UI_StartDemoLoop
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_StartDemoLoop() {
    trap_Cmd_ExecuteText(EXEC_APPEND, c!("d1\n"));
}

// NeedCDAction, NeedCDKeyAction: #ifndef MISSIONPACK

#[no_mangle]
pub unsafe extern "C" fn UI_Argv(arg: c_int) -> *mut c_char {
    static mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    trap_Argv(arg, buffer.as_mut_ptr(), buffer.len() as c_int);

    buffer.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn UI_Cvar_VariableString(var_name: *const c_char) -> *mut c_char {
    static mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    trap_Cvar_VariableStringBuffer(var_name, buffer.as_mut_ptr(), buffer.len() as c_int);

    buffer.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn UI_SetBestScores(newInfo: *mut postGameInfo_t, postGame: qboolean) {
    let n = &*newInfo;
    trap_Cvar_Set(c!("ui_scoreAccuracy"), va(c!("%i%%"), n.accuracy));
    trap_Cvar_Set(c!("ui_scoreImpressives"), va(c!("%i"), n.impressives));
    trap_Cvar_Set(c!("ui_scoreExcellents"), va(c!("%i"), n.excellents));
    trap_Cvar_Set(c!("ui_scoreDefends"), va(c!("%i"), n.defends));
    trap_Cvar_Set(c!("ui_scoreAssists"), va(c!("%i"), n.assists));
    trap_Cvar_Set(c!("ui_scoreGauntlets"), va(c!("%i"), n.gauntlets));
    trap_Cvar_Set(c!("ui_scoreScore"), va(c!("%i"), n.score));
    trap_Cvar_Set(c!("ui_scorePerfect"), va(c!("%i"), n.perfects));
    trap_Cvar_Set(c!("ui_scoreTeam"), va(c!("%i to %i"), n.redScore, n.blueScore));
    trap_Cvar_Set(c!("ui_scoreBase"), va(c!("%i"), n.baseScore));
    trap_Cvar_Set(c!("ui_scoreTimeBonus"), va(c!("%i"), n.timeBonus));
    trap_Cvar_Set(c!("ui_scoreSkillBonus"), va(c!("%i"), n.skillBonus));
    trap_Cvar_Set(c!("ui_scoreShutoutBonus"), va(c!("%i"), n.shutoutBonus));
    trap_Cvar_Set(c!("ui_scoreTime"), va(c!("%02i:%02i"), n.time / 60, n.time % 60));
    trap_Cvar_Set(c!("ui_scoreCaptures"), va(c!("%i"), n.captures));
    if postGame != 0 {
        trap_Cvar_Set(c!("ui_scoreAccuracy2"), va(c!("%i%%"), n.accuracy));
        trap_Cvar_Set(c!("ui_scoreImpressives2"), va(c!("%i"), n.impressives));
        trap_Cvar_Set(c!("ui_scoreExcellents2"), va(c!("%i"), n.excellents));
        trap_Cvar_Set(c!("ui_scoreDefends2"), va(c!("%i"), n.defends));
        trap_Cvar_Set(c!("ui_scoreAssists2"), va(c!("%i"), n.assists));
        trap_Cvar_Set(c!("ui_scoreGauntlets2"), va(c!("%i"), n.gauntlets));
        trap_Cvar_Set(c!("ui_scoreScore2"), va(c!("%i"), n.score));
        trap_Cvar_Set(c!("ui_scorePerfect2"), va(c!("%i"), n.perfects));
        trap_Cvar_Set(c!("ui_scoreTeam2"), va(c!("%i to %i"), n.redScore, n.blueScore));
        trap_Cvar_Set(c!("ui_scoreBase2"), va(c!("%i"), n.baseScore));
        trap_Cvar_Set(c!("ui_scoreTimeBonus2"), va(c!("%i"), n.timeBonus));
        trap_Cvar_Set(c!("ui_scoreSkillBonus2"), va(c!("%i"), n.skillBonus));
        trap_Cvar_Set(c!("ui_scoreShutoutBonus2"), va(c!("%i"), n.shutoutBonus));
        trap_Cvar_Set(c!("ui_scoreTime2"), va(c!("%02i:%02i"), n.time / 60, n.time % 60));
        trap_Cvar_Set(c!("ui_scoreCaptures2"), va(c!("%i"), n.captures));
    }
}

#[no_mangle]
pub unsafe extern "C" fn UI_LoadBestScores(map: *const c_char, game: c_int) {
    let mut fileName = [0 as c_char; MAX_QPATH as usize];
    let mut f: fileHandle_t = 0;
    let mut newInfo: postGameInfo_t = std::mem::zeroed();
    memset(addr_of_mut!(newInfo) as *mut c_void, 0, size_of::<postGameInfo_t>());
    Com_sprintf(fileName.as_mut_ptr(), MAX_QPATH, c!("games/%s_%i.game"), map, game);
    if trap_FS_FOpenFile(fileName.as_ptr(), &mut f, FS_READ) >= 0 {
        let mut size: c_int = 0;
        trap_FS_Read(addr_of_mut!(size) as *mut c_void, size_of::<c_int>() as c_int, f);
        if size == size_of::<postGameInfo_t>() as c_int {
            trap_FS_Read(addr_of_mut!(newInfo) as *mut c_void, size_of::<postGameInfo_t>() as c_int, f);
        }
        trap_FS_FCloseFile(f);
    }
    UI_SetBestScores(&mut newInfo, qfalse);

    Com_sprintf(
        fileName.as_mut_ptr(),
        MAX_QPATH,
        c!("demos/%s_%d.dm_%d"),
        map,
        game,
        c_ftoi(trap_Cvar_VariableValue(c!("protocol"))),
    );
    uiInfo.demoAvailable = qfalse;
    if trap_FS_FOpenFile(fileName.as_ptr(), &mut f, FS_READ) >= 0 {
        uiInfo.demoAvailable = qtrue;
        trap_FS_FCloseFile(f);
    }
}

/*
===============
UI_ClearScores
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ClearScores() {
    let mut gameList = [0 as c_char; 4096];
    let mut gameFile: *mut c_char;
    let mut i: c_int;
    let mut len: c_int;
    let count: c_int;
    let mut size: c_int;
    let mut f: fileHandle_t = 0;
    let mut newInfo: postGameInfo_t = std::mem::zeroed();

    count = trap_FS_GetFileList(c!("games"), c!("game"), gameList.as_mut_ptr(), gameList.len() as c_int);

    size = size_of::<postGameInfo_t>() as c_int;
    memset(addr_of_mut!(newInfo) as *mut c_void, 0, size as usize);

    if count > 0 {
        gameFile = gameList.as_mut_ptr();
        i = 0;
        while i < count {
            // the C walks on past the buffer's end (see the module doc)
            if gameFile >= gameList.as_mut_ptr().add(gameList.len()) {
                break;
            }
            len = strlen(gameFile) as c_int;
            if trap_FS_FOpenFile(va(c!("games/%s"), gameFile), &mut f, FS_WRITE) >= 0 {
                trap_FS_Write(addr_of_mut!(size) as *const c_void, size_of::<c_int>() as c_int, f);
                trap_FS_Write(addr_of_mut!(newInfo) as *const c_void, size, f);
                trap_FS_FCloseFile(f);
            }
            gameFile = gameFile.offset(len as isize + 1);
            i += 1;
        }
    }

    UI_SetBestScores(&mut newInfo, qfalse);
}

unsafe fn UI_Cache_f() {
    Display_CacheAll();
}

/*
=======================
UI_CalcPostGameStats
=======================
*/
unsafe fn UI_CalcPostGameStats() {
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let mut fileName = [0 as c_char; MAX_QPATH as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut f: fileHandle_t = 0;
    let mut size: c_int;
    let game: c_int;
    let time: c_int;
    let adjustedTime: c_int;
    let mut oldInfo: postGameInfo_t = std::mem::zeroed();
    let mut newInfo: postGameInfo_t = std::mem::zeroed();
    let newHigh: qboolean;

    trap_GetConfigString(CS_SERVERINFO, info.as_mut_ptr(), info.len() as c_int);
    Q_strncpyz(map.as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("mapname")), map.len() as c_int);
    game = atoi(Info_ValueForKey(info.as_ptr(), c!("g_gametype")));

    // compose file name
    Com_sprintf(fileName.as_mut_ptr(), MAX_QPATH, c!("games/%s_%i.game"), map.as_ptr(), game);
    // see if we have one already
    memset(addr_of_mut!(oldInfo) as *mut c_void, 0, size_of::<postGameInfo_t>());
    if trap_FS_FOpenFile(fileName.as_ptr(), &mut f, FS_READ) >= 0 {
        // if so load it
        size = 0;
        trap_FS_Read(addr_of_mut!(size) as *mut c_void, size_of::<c_int>() as c_int, f);
        if size == size_of::<postGameInfo_t>() as c_int {
            trap_FS_Read(addr_of_mut!(oldInfo) as *mut c_void, size_of::<postGameInfo_t>() as c_int, f);
        }
        trap_FS_FCloseFile(f);
    }

    newInfo.accuracy = atoi(UI_Argv(3));
    newInfo.impressives = atoi(UI_Argv(4));
    newInfo.excellents = atoi(UI_Argv(5));
    newInfo.defends = atoi(UI_Argv(6));
    newInfo.assists = atoi(UI_Argv(7));
    newInfo.gauntlets = atoi(UI_Argv(8));
    newInfo.baseScore = atoi(UI_Argv(9));
    newInfo.perfects = atoi(UI_Argv(10));
    newInfo.redScore = atoi(UI_Argv(11));
    newInfo.blueScore = atoi(UI_Argv(12));
    time = atoi(UI_Argv(13));
    newInfo.captures = atoi(UI_Argv(14));

    newInfo.time = c_ftoi((time as f32 - trap_Cvar_VariableValue(c!("ui_matchStartTime"))) / 1000.0);
    // unchecked in the C (see the module doc)
    if ui_currentMap.integer < 0 || ui_currentMap.integer >= MAX_MAPS || game < 0 || game >= MAX_GAMETYPES {
        Com_Error(
            ERR_DROP,
            c!("UI_CalcPostGameStats: map %i, game type %i out of range"),
            ui_currentMap.integer,
            game,
        );
    }
    adjustedTime = uiInfo.mapList[ui_currentMap.integer as usize].timeToBeat[game as usize];
    if newInfo.time < adjustedTime {
        newInfo.timeBonus = adjustedTime.wrapping_sub(newInfo.time).wrapping_mul(10);
    } else {
        newInfo.timeBonus = 0;
    }

    if newInfo.redScore > newInfo.blueScore && newInfo.blueScore <= 0 {
        newInfo.shutoutBonus = 100;
    } else {
        newInfo.shutoutBonus = 0;
    }

    newInfo.skillBonus = c_ftoi(trap_Cvar_VariableValue(c!("g_spSkill")));
    if newInfo.skillBonus <= 0 {
        newInfo.skillBonus = 1;
    }
    newInfo.score = newInfo.baseScore.wrapping_add(newInfo.shutoutBonus).wrapping_add(newInfo.timeBonus);
    newInfo.score = newInfo.score.wrapping_mul(newInfo.skillBonus);

    // see if the score is higher for this one
    newHigh = (newInfo.redScore > newInfo.blueScore && newInfo.score > oldInfo.score) as qboolean;

    if newHigh != 0 {
        // if so write out the new one
        uiInfo.newHighScoreTime = uiInfo.uiDC.realTime.wrapping_add(20000);
        if trap_FS_FOpenFile(fileName.as_ptr(), &mut f, FS_WRITE) >= 0 {
            size = size_of::<postGameInfo_t>() as c_int;
            trap_FS_Write(addr_of_mut!(size) as *const c_void, size_of::<c_int>() as c_int, f);
            trap_FS_Write(addr_of_mut!(newInfo) as *const c_void, size_of::<postGameInfo_t>() as c_int, f);
            trap_FS_FCloseFile(f);
        }
    }

    if newInfo.time < oldInfo.time {
        uiInfo.newBestTime = uiInfo.uiDC.realTime.wrapping_add(20000);
    }

    // put back all the ui overrides
    trap_Cvar_Set(c!("capturelimit"), UI_Cvar_VariableString(c!("ui_saveCaptureLimit")));
    trap_Cvar_Set(c!("fraglimit"), UI_Cvar_VariableString(c!("ui_saveFragLimit")));
    trap_Cvar_Set(c!("cg_drawTimer"), UI_Cvar_VariableString(c!("ui_drawTimer")));
    trap_Cvar_Set(c!("g_doWarmup"), UI_Cvar_VariableString(c!("ui_doWarmup")));
    trap_Cvar_Set(c!("g_Warmup"), UI_Cvar_VariableString(c!("ui_Warmup")));
    trap_Cvar_Set(c!("sv_pure"), UI_Cvar_VariableString(c!("ui_pure")));
    trap_Cvar_Set(c!("g_friendlyFire"), UI_Cvar_VariableString(c!("ui_friendlyFire")));

    UI_SetBestScores(&mut newInfo, qtrue);
    UI_ShowPostGame(newHigh);
}

/*
=================
UI_ConsoleCommand
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_ConsoleCommand(realTime: c_int) -> qboolean {
    let cmd: *mut c_char;

    uiInfo.uiDC.frameTime = realTime.wrapping_sub(uiInfo.uiDC.realTime);
    uiInfo.uiDC.realTime = realTime;

    cmd = UI_Argv(0);

    // ensure minimum menu data is available
    //Menu_Cache();

    if Q_stricmp(cmd, c!("ui_test")) == 0 {
        UI_ShowPostGame(qtrue);
    }

    if Q_stricmp(cmd, c!("ui_report")) == 0 {
        UI_Report();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_load")) == 0 {
        UI_Load();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("remapShader")) == 0 {
        if trap_Argc() == 4 {
            let mut shader1 = [0 as c_char; MAX_QPATH as usize];
            let mut shader2 = [0 as c_char; MAX_QPATH as usize];
            Q_strncpyz(shader1.as_mut_ptr(), UI_Argv(1), shader1.len() as c_int);
            Q_strncpyz(shader2.as_mut_ptr(), UI_Argv(2), shader2.len() as c_int);
            trap_R_RemapShader(shader1.as_ptr(), shader2.as_ptr(), UI_Argv(3));
            return qtrue;
        }
    }

    if Q_stricmp(cmd, c!("postgame")) == 0 {
        UI_CalcPostGameStats();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cache")) == 0 {
        UI_Cache_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_teamOrders")) == 0 {
        //UI_TeamOrdersMenu_f();
        return qtrue;
    }

    if Q_stricmp(cmd, c!("ui_cdkey")) == 0 {
        //UI_CDKeyMenu_f();
        return qtrue;
    }

    qfalse
}

/*
=================
UI_Shutdown
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_Shutdown() {}

/*
================
UI_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) {
    // expect valid pointers
    // (#if 0: the scale and bias of q3_ui)

    *x *= uiInfo.uiDC.xscale;
    *y *= uiInfo.uiDC.yscale;
    *w *= uiInfo.uiDC.xscale;
    *h *= uiInfo.uiDC.yscale;
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawNamedPic(mut x: f32, mut y: f32, mut width: f32, mut height: f32, picname: *const c_char) {
    let hShader: qhandle_t;

    hShader = trap_R_RegisterShaderNoMip(picname);
    UI_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 1.0, 1.0, hShader);
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawHandlePic(mut x: f32, mut y: f32, mut w: f32, mut h: f32, hShader: qhandle_t) {
    let s0: f32;
    let s1: f32;
    let t0: f32;
    let t1: f32;

    if w < 0.0 {
        // flip about vertical
        w = -w;
        s0 = 1.0;
        s1 = 0.0;
    } else {
        s0 = 0.0;
        s1 = 1.0;
    }

    if h < 0.0 {
        // flip about horizontal
        h = -h;
        t0 = 1.0;
        t1 = 0.0;
    } else {
        t0 = 0.0;
        t1 = 1.0;
    }

    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s0, t0, s1, t1, hShader);
}

/*
================
UI_FillRect

Coordinates are 640*480 virtual values
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_FillRect(mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: *const f32) {
    trap_R_SetColor(color);

    UI_AdjustFrom640(&mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawSides(mut x: f32, mut y: f32, mut w: f32, mut h: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, 1.0, h, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x + w - 1.0, y, 1.0, h, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawTopBottom(mut x: f32, mut y: f32, mut w: f32, mut h: f32) {
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, 1.0, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
    trap_R_DrawStretchPic(x, y + h - 1.0, w, 1.0, 0.0, 0.0, 0.0, 0.0, uiInfo.uiDC.whiteShader);
}

/*
================
UI_DrawRect

Coordinates are 640*480 virtual values
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_DrawRect(x: f32, y: f32, width: f32, height: f32, color: *const f32) {
    trap_R_SetColor(color);

    UI_DrawTopBottom(x, y, width, height);
    UI_DrawSides(x, y, width, height);

    trap_R_SetColor(null());
}

#[no_mangle]
pub unsafe extern "C" fn UI_SetColor(rgba: *const f32) {
    trap_R_SetColor(rgba);
}

#[no_mangle]
pub unsafe extern "C" fn UI_UpdateScreen() {
    trap_UpdateScreen();
}

#[no_mangle]
pub unsafe extern "C" fn UI_DrawTextBox(x: c_int, y: c_int, width: c_int, lines: c_int) {
    UI_FillRect(
        x.wrapping_add(BIGCHAR_WIDTH / 2) as f32,
        y.wrapping_add(BIGCHAR_HEIGHT / 2) as f32,
        width.wrapping_add(1).wrapping_mul(BIGCHAR_WIDTH) as f32,
        lines.wrapping_add(1).wrapping_mul(BIGCHAR_HEIGHT) as f32,
        colorBlack.as_ptr(),
    );
    UI_DrawRect(
        x.wrapping_add(BIGCHAR_WIDTH / 2) as f32,
        y.wrapping_add(BIGCHAR_HEIGHT / 2) as f32,
        width.wrapping_add(1).wrapping_mul(BIGCHAR_WIDTH) as f32,
        lines.wrapping_add(1).wrapping_mul(BIGCHAR_HEIGHT) as f32,
        colorWhite.as_ptr(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn UI_CursorInRect(x: c_int, y: c_int, width: c_int, height: c_int) -> qboolean {
    if uiInfo.uiDC.cursorx < x
        || uiInfo.uiDC.cursory < y
        || uiInfo.uiDC.cursorx > x.wrapping_add(width)
        || uiInfo.uiDC.cursory > y.wrapping_add(height)
    {
        return qfalse;
    }

    qtrue
}
