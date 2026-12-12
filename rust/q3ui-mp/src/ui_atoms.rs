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
//! - The best scores' file holds postGameInfo_t's ints in the machine's byte
//!   order, as the C wrote the struct.
//! - UI_ClearScores walks the engine's file list `count` names on, without
//!   looking at the end of its 4096-byte buffer: here the walk stops there.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

// these are here so the functions in q_shared.c can link
// (#ifndef UI_HARD_LINKED): q_shared.h's Com_Error and Com_Printf, which
// the module defines for q3bg's bg_misc.c (C variadics), the module's own:
// the calls are lib.rs's com_error! and com_printf!, which format at the
// call site and pass the text here

/// Com_Error (com_error!, the module's): does not return (trap_Error
/// leaves vmMain). `msg` is cut to the C's 1024-byte buffer.
pub fn Com_Error(_level: c_int, msg: &CStr) -> ! {
    let mut text = [0 as c_char; 1024];

    Q_strncpyz(&mut text, msg);

    trap_Error(&cstr(&text));
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's), and uiDC.Print. `msg` is cut to
/// the C's 1024-byte buffer.
pub fn Com_Printf(msg: &CStr) {
    let mut text = [0 as c_char; 1024];

    Q_strncpyz(&mut text, msg);

    trap_Print(&cstr(&text));
}

// NeedCDAction, NeedCDKeyAction: #ifndef MISSIONPACK

pub fn UI_Argv(arg: c_int) -> CString {
    let mut buffer = [0 as c_char; MAX_STRING_CHARS as usize];
    trap_Argv(arg, &mut buffer);

    cstr(&buffer).to_owned()
}

pub fn UI_Cvar_VariableString(var_name: &CStr) -> CString {
    let mut buffer = [0 as c_char; MAX_STRING_CHARS as usize];
    trap_Cvar_VariableStringBuffer(var_name, &mut buffer);

    cstr(&buffer).to_owned()
}

impl postGameInfo_s {
    /// the C's struct as the file holds it
    fn to_bytes(&self) -> [u8; 64] {
        let v = [
            self.score,
            self.redScore,
            self.blueScore,
            self.perfects,
            self.accuracy,
            self.impressives,
            self.excellents,
            self.defends,
            self.assists,
            self.gauntlets,
            self.captures,
            self.time,
            self.timeBonus,
            self.shutoutBonus,
            self.skillBonus,
            self.baseScore,
        ];
        let mut b = [0u8; 64];
        for (i, x) in v.iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&x.to_ne_bytes());
        }
        b
    }

    fn from_bytes(b: &[u8; 64]) -> postGameInfo_s {
        let x = |i: usize| c_int::from_ne_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        postGameInfo_s {
            score: x(0),
            redScore: x(1),
            blueScore: x(2),
            perfects: x(3),
            accuracy: x(4),
            impressives: x(5),
            excellents: x(6),
            defends: x(7),
            assists: x(8),
            gauntlets: x(9),
            captures: x(10),
            time: x(11),
            timeBonus: x(12),
            shutoutBonus: x(13),
            skillBonus: x(14),
            baseScore: x(15),
        }
    }
}

/// sizeof(postGameInfo_t)
const POSTGAMEINFO_SIZE: c_int = 64;

/// The postGameInfo_t file's contents (zeros when there is none)
fn UI_ReadPostGameInfo(fileName: &CStr) -> postGameInfo_t {
    let mut f: fileHandle_t = 0;
    let mut info = q3zero::zeroed();
    if trap_FS_FOpenFile(fileName, Some(&mut f), FS_READ) >= 0 {
        let mut sz = [0u8; 4];
        trap_FS_Read(&mut sz, f);
        if c_int::from_ne_bytes(sz) == POSTGAMEINFO_SIZE {
            let mut b = [0u8; 64];
            trap_FS_Read(&mut b, f);
            info = postGameInfo_s::from_bytes(&b);
        }
        trap_FS_FCloseFile(f);
    }
    info
}

pub fn UI_SetBestScores(n: &postGameInfo_t, postGame: qboolean) {
    trap_Cvar_Set(c"ui_scoreAccuracy", &va!(c"%i%%", n.accuracy));
    trap_Cvar_Set(c"ui_scoreImpressives", &va!(c"%i", n.impressives));
    trap_Cvar_Set(c"ui_scoreExcellents", &va!(c"%i", n.excellents));
    trap_Cvar_Set(c"ui_scoreDefends", &va!(c"%i", n.defends));
    trap_Cvar_Set(c"ui_scoreAssists", &va!(c"%i", n.assists));
    trap_Cvar_Set(c"ui_scoreGauntlets", &va!(c"%i", n.gauntlets));
    trap_Cvar_Set(c"ui_scoreScore", &va!(c"%i", n.score));
    trap_Cvar_Set(c"ui_scorePerfect", &va!(c"%i", n.perfects));
    trap_Cvar_Set(c"ui_scoreTeam", &va!(c"%i to %i", n.redScore, n.blueScore));
    trap_Cvar_Set(c"ui_scoreBase", &va!(c"%i", n.baseScore));
    trap_Cvar_Set(c"ui_scoreTimeBonus", &va!(c"%i", n.timeBonus));
    trap_Cvar_Set(c"ui_scoreSkillBonus", &va!(c"%i", n.skillBonus));
    trap_Cvar_Set(c"ui_scoreShutoutBonus", &va!(c"%i", n.shutoutBonus));
    trap_Cvar_Set(c"ui_scoreTime", &va!(c"%02i:%02i", n.time / 60, n.time % 60));
    trap_Cvar_Set(c"ui_scoreCaptures", &va!(c"%i", n.captures));
    if postGame != 0 {
        trap_Cvar_Set(c"ui_scoreAccuracy2", &va!(c"%i%%", n.accuracy));
        trap_Cvar_Set(c"ui_scoreImpressives2", &va!(c"%i", n.impressives));
        trap_Cvar_Set(c"ui_scoreExcellents2", &va!(c"%i", n.excellents));
        trap_Cvar_Set(c"ui_scoreDefends2", &va!(c"%i", n.defends));
        trap_Cvar_Set(c"ui_scoreAssists2", &va!(c"%i", n.assists));
        trap_Cvar_Set(c"ui_scoreGauntlets2", &va!(c"%i", n.gauntlets));
        trap_Cvar_Set(c"ui_scoreScore2", &va!(c"%i", n.score));
        trap_Cvar_Set(c"ui_scorePerfect2", &va!(c"%i", n.perfects));
        trap_Cvar_Set(c"ui_scoreTeam2", &va!(c"%i to %i", n.redScore, n.blueScore));
        trap_Cvar_Set(c"ui_scoreBase2", &va!(c"%i", n.baseScore));
        trap_Cvar_Set(c"ui_scoreTimeBonus2", &va!(c"%i", n.timeBonus));
        trap_Cvar_Set(c"ui_scoreSkillBonus2", &va!(c"%i", n.skillBonus));
        trap_Cvar_Set(c"ui_scoreShutoutBonus2", &va!(c"%i", n.shutoutBonus));
        trap_Cvar_Set(c"ui_scoreTime2", &va!(c"%02i:%02i", n.time / 60, n.time % 60));
        trap_Cvar_Set(c"ui_scoreCaptures2", &va!(c"%i", n.captures));
    }
}

pub fn UI_LoadBestScores(ui: &mut UiState, map: Option<PStr>, game: c_int) {
    let mut fileName = [0 as c_char; MAX_QPATH as usize];
    let mut f: fileHandle_t = 0;
    let map = ui.pn(map).to_owned();
    com_sprintf!(&mut fileName, c"games/%s_%i.game", &map, game);
    let newInfo = UI_ReadPostGameInfo(&cstr(&fileName));
    UI_SetBestScores(&newInfo, qfalse);

    com_sprintf!(&mut fileName, c"demos/%s_%d.dm_%d", &map, game, c_ftoi(trap_Cvar_VariableValue(c"protocol")));
    ui.uiInfo.demoAvailable = qfalse;
    if trap_FS_FOpenFile(&cstr(&fileName), Some(&mut f), FS_READ) >= 0 {
        ui.uiInfo.demoAvailable = qtrue;
        trap_FS_FCloseFile(f);
    }
}

/*
===============
UI_ClearScores
===============
*/
pub fn UI_ClearScores() {
    let mut gameList = [0 as c_char; 4096];
    let mut gameFile: usize;
    let mut i: c_int;
    let mut len: usize;
    let count: c_int;
    let mut f: fileHandle_t = 0;
    let newInfo: postGameInfo_t = q3zero::zeroed();

    count = trap_FS_GetFileList(c"games", c"game", &mut gameList);

    if count > 0 {
        gameFile = 0;
        i = 0;
        while i < count {
            // the C walks on past the buffer's end (see the module doc)
            if gameFile >= gameList.len() {
                break;
            }
            len = strlen_c(&gameList[gameFile..]);
            if trap_FS_FOpenFile(&va!(c"games/%s", cstr(&gameList[gameFile..])), Some(&mut f), FS_WRITE) >= 0 {
                trap_FS_Write(&POSTGAMEINFO_SIZE.to_ne_bytes(), f);
                trap_FS_Write(&newInfo.to_bytes(), f);
                trap_FS_FCloseFile(f);
            }
            gameFile += len + 1;
            i += 1;
        }
    }

    UI_SetBestScores(&newInfo, qfalse);
}

fn UI_Cache_f(ui: &mut UiState) {
    Display_CacheAll(ui);
}

/*
=======================
UI_CalcPostGameStats
=======================
*/
fn UI_CalcPostGameStats(ui: &mut UiState) {
    let mut fileName = [0 as c_char; MAX_QPATH as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut f: fileHandle_t = 0;
    let game: c_int;
    let time: c_int;
    let adjustedTime: c_int;
    let oldInfo: postGameInfo_t;
    let mut newInfo: postGameInfo_t = q3zero::zeroed();
    let newHigh: qboolean;

    trap_GetConfigString(CS_SERVERINFO, &mut info);
    let map = Info_ValueForKey(&cstr(&info), c"mapname");
    game = atoi(&Info_ValueForKey(&cstr(&info), c"g_gametype"));

    // compose file name
    com_sprintf!(&mut fileName, c"games/%s_%i.game", &map, game);
    // see if we have one already
    // if so load it
    oldInfo = UI_ReadPostGameInfo(&cstr(&fileName));

    newInfo.accuracy = atoi(&UI_Argv(3));
    newInfo.impressives = atoi(&UI_Argv(4));
    newInfo.excellents = atoi(&UI_Argv(5));
    newInfo.defends = atoi(&UI_Argv(6));
    newInfo.assists = atoi(&UI_Argv(7));
    newInfo.gauntlets = atoi(&UI_Argv(8));
    newInfo.baseScore = atoi(&UI_Argv(9));
    newInfo.perfects = atoi(&UI_Argv(10));
    newInfo.redScore = atoi(&UI_Argv(11));
    newInfo.blueScore = atoi(&UI_Argv(12));
    time = atoi(&UI_Argv(13));
    newInfo.captures = atoi(&UI_Argv(14));

    newInfo.time = c_ftoi((time as f32 - trap_Cvar_VariableValue(c"ui_matchStartTime")) / 1000.0);
    // unchecked in the C (see the module doc)
    if ui.cv.ui_currentMap.integer < 0
        || ui.cv.ui_currentMap.integer >= MAX_MAPS
        || game < 0
        || game >= MAX_GAMETYPES
    {
        com_error!(
            ERR_DROP as c_int,
            c"UI_CalcPostGameStats: map %i, game type %i out of range",
            ui.cv.ui_currentMap.integer,
            game,
        );
    }
    adjustedTime = ui.uiInfo.mapList[ui.cv.ui_currentMap.integer as usize].timeToBeat[game as usize];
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

    newInfo.skillBonus = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
    if newInfo.skillBonus <= 0 {
        newInfo.skillBonus = 1;
    }
    newInfo.score = newInfo.baseScore.wrapping_add(newInfo.shutoutBonus).wrapping_add(newInfo.timeBonus);
    newInfo.score = newInfo.score.wrapping_mul(newInfo.skillBonus);

    // see if the score is higher for this one
    newHigh = (newInfo.redScore > newInfo.blueScore && newInfo.score > oldInfo.score) as qboolean;

    if newHigh != 0 {
        // if so write out the new one
        ui.uiInfo.newHighScoreTime = ui.sh.DC.realTime.wrapping_add(20000);
        if trap_FS_FOpenFile(&cstr(&fileName), Some(&mut f), FS_WRITE) >= 0 {
            trap_FS_Write(&POSTGAMEINFO_SIZE.to_ne_bytes(), f);
            trap_FS_Write(&newInfo.to_bytes(), f);
            trap_FS_FCloseFile(f);
        }
    }

    if newInfo.time < oldInfo.time {
        ui.uiInfo.newBestTime = ui.sh.DC.realTime.wrapping_add(20000);
    }

    // put back all the ui overrides
    trap_Cvar_Set(c"capturelimit", &UI_Cvar_VariableString(c"ui_saveCaptureLimit"));
    trap_Cvar_Set(c"fraglimit", &UI_Cvar_VariableString(c"ui_saveFragLimit"));
    trap_Cvar_Set(c"cg_drawTimer", &UI_Cvar_VariableString(c"ui_drawTimer"));
    trap_Cvar_Set(c"g_doWarmup", &UI_Cvar_VariableString(c"ui_doWarmup"));
    trap_Cvar_Set(c"g_Warmup", &UI_Cvar_VariableString(c"ui_Warmup"));
    trap_Cvar_Set(c"sv_pure", &UI_Cvar_VariableString(c"ui_pure"));
    trap_Cvar_Set(c"g_friendlyFire", &UI_Cvar_VariableString(c"ui_friendlyFire"));

    UI_SetBestScores(&newInfo, qtrue);
    UI_ShowPostGame(ui, newHigh);
}

/*
=================
UI_ConsoleCommand
=================
*/
pub fn UI_ConsoleCommand(ui: &mut UiState, realTime: c_int) -> qboolean {
    ui.sh.DC.frameTime = realTime.wrapping_sub(ui.sh.DC.realTime);
    ui.sh.DC.realTime = realTime;

    let cmd = UI_Argv(0);

    // ensure minimum menu data is available
    //Menu_Cache();

    if Q_stricmp(&cmd, c"ui_test") == 0 {
        UI_ShowPostGame(ui, qtrue);
    }

    if Q_stricmp(&cmd, c"ui_report") == 0 {
        UI_Report(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_load") == 0 {
        UI_Load(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"remapShader") == 0 {
        if trap_Argc() == 4 {
            let mut shader1 = [0 as c_char; MAX_QPATH as usize];
            let mut shader2 = [0 as c_char; MAX_QPATH as usize];
            Q_strncpyz(&mut shader1, &UI_Argv(1));
            Q_strncpyz(&mut shader2, &UI_Argv(2));
            trap_R_RemapShader(&cstr(&shader1), &cstr(&shader2), &UI_Argv(3));
            return qtrue;
        }
    }

    if Q_stricmp(&cmd, c"postgame") == 0 {
        UI_CalcPostGameStats(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_cache") == 0 {
        UI_Cache_f(ui);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_teamOrders") == 0 {
        //UI_TeamOrdersMenu_f();
        return qtrue;
    }

    if Q_stricmp(&cmd, c"ui_cdkey") == 0 {
        //UI_CDKeyMenu_f();
        return qtrue;
    }

    qfalse
}

/*
================
UI_AdjustFrom640

Adjusted for resolution and screen aspect ratio
================
*/
pub fn UI_AdjustFrom640(ui: &UiState, x: &mut f32, y: &mut f32, w: &mut f32, h: &mut f32) {
    // (#if 0: the scale and bias of q3_ui)

    *x *= ui.sh.DC.xscale;
    *y *= ui.sh.DC.yscale;
    *w *= ui.sh.DC.xscale;
    *h *= ui.sh.DC.yscale;
}

pub fn UI_DrawHandlePic(ui: &UiState, mut x: f32, mut y: f32, mut w: f32, mut h: f32, hShader: qhandle_t) {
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

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    trap_R_DrawStretchPic(x, y, w, h, s0, t0, s1, t1, hShader);
}

/*
================
UI_FillRect

Coordinates are 640*480 virtual values
=================
*/
pub fn UI_FillRect(ui: &UiState, mut x: f32, mut y: f32, mut width: f32, mut height: f32, color: &vec4_t) {
    trap_R_SetColor(Some(color));

    UI_AdjustFrom640(ui, &mut x, &mut y, &mut width, &mut height);
    trap_R_DrawStretchPic(x, y, width, height, 0.0, 0.0, 0.0, 0.0, ui.sh.DC.whiteShader);

    trap_R_SetColor(None);
}

pub fn UI_SetColor(rgba: Option<&vec4_t>) {
    trap_R_SetColor(rgba);
}
