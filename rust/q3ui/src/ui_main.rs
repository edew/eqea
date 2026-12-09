//! ui_main.c: vmMain, the only way control passes into the module, and
//! the ui's cvars.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
================
vmMain

This is the only way control passes into the module.
This must be the very first function compiled into the .qvm file
================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)] // the engine dlsyms it; the tests (test-api) call it by path
#[allow(unused_variables)]
pub unsafe extern "C" fn vmMain(
    command: c_int,
    arg0: c_int,
    arg1: c_int,
    arg2: c_int,
    arg3: c_int,
    arg4: c_int,
    arg5: c_int,
    arg6: c_int,
    arg7: c_int,
    arg8: c_int,
    arg9: c_int,
    arg10: c_int,
    arg11: c_int,
) -> isize {
    match command as uiExport_t {
        UI_GETAPIVERSION => return UI_API_VERSION as isize,

        UI_INIT => {
            UI_Init();
            return 0;
        }

        UI_SHUTDOWN => {
            UI_Shutdown();
            return 0;
        }

        UI_KEY_EVENT => {
            UI_KeyEvent(arg0, arg1);
            return 0;
        }

        UI_MOUSE_EVENT => {
            UI_MouseEvent(arg0, arg1);
            return 0;
        }

        UI_REFRESH => {
            UI_Refresh(arg0);
            return 0;
        }

        UI_IS_FULLSCREEN => return UI_IsFullscreen() as c_int as isize,

        UI_SET_ACTIVE_MENU => {
            UI_SetActiveMenu(arg0 as uiMenuCommand_t);
            return 0;
        }

        UI_CONSOLE_COMMAND => return UI_ConsoleCommand(arg0) as c_int as isize,

        UI_DRAW_CONNECT_SCREEN => {
            UI_DrawConnectScreen(arg0 as qboolean);
            return 0;
        }
        // mod authors need to observe this
        UI_HASUNIQUECDKEY => return qtrue as isize, // bk010117 - change this to qfalse for mods!
        _ => {}
    }

    -1
}

/*
================
cvars
================
*/

#[repr(C)]
struct cvarTable_t {
    vmCvar: *mut vmCvar_t,
    cvarName: *mut c_char,
    defaultString: *mut c_char,
    cvarFlags: c_int,
}

#[no_mangle]
pub static mut ui_ffa_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ffa_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_tourney_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_tourney_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_fraglimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_team_friendly: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_capturelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_timelimit: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_ctf_friendly: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_arenasFile: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_botsFile: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spScores5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spAwards: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spVideos: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spSkill: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_spSelection: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserMaster: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserGameType: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserSortKey: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserShowFull: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_browserShowEmpty: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_brassTime: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_drawCrosshair: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_drawCrosshairNames: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_marks: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server1: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server2: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server3: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server4: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server5: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server6: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server7: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server8: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server9: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server10: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server11: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server12: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server13: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server14: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server15: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_server16: vmCvar_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut ui_cdkeychecked: vmCvar_t = unsafe { std::mem::zeroed() };

/// `{ &cvar, "name", "default", flags }`
macro_rules! cv {
    ($v:ident, $name:literal, $def:literal, $flags:expr) => {
        cvarTable_t { vmCvar: addr_of_mut!($v), cvarName: c!($name) as *mut c_char, defaultString: c!($def) as *mut c_char, cvarFlags: $flags }
    };
}

// bk001129 - made static to avoid aliasing.
static mut cvarTable: [cvarTable_t; 47] = [
    cv!(ui_ffa_fraglimit, "ui_ffa_fraglimit", "20", CVAR_ARCHIVE),
    cv!(ui_ffa_timelimit, "ui_ffa_timelimit", "0", CVAR_ARCHIVE),
    cv!(ui_tourney_fraglimit, "ui_tourney_fraglimit", "0", CVAR_ARCHIVE),
    cv!(ui_tourney_timelimit, "ui_tourney_timelimit", "15", CVAR_ARCHIVE),
    cv!(ui_team_fraglimit, "ui_team_fraglimit", "0", CVAR_ARCHIVE),
    cv!(ui_team_timelimit, "ui_team_timelimit", "20", CVAR_ARCHIVE),
    cv!(ui_team_friendly, "ui_team_friendly", "1", CVAR_ARCHIVE),
    cv!(ui_ctf_capturelimit, "ui_ctf_capturelimit", "8", CVAR_ARCHIVE),
    cv!(ui_ctf_timelimit, "ui_ctf_timelimit", "30", CVAR_ARCHIVE),
    cv!(ui_ctf_friendly, "ui_ctf_friendly", "0", CVAR_ARCHIVE),
    cv!(ui_arenasFile, "g_arenasFile", "", CVAR_INIT | CVAR_ROM),
    cv!(ui_botsFile, "g_botsFile", "", CVAR_INIT | CVAR_ROM),
    cv!(ui_spScores1, "g_spScores1", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores2, "g_spScores2", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores3, "g_spScores3", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores4, "g_spScores4", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spScores5, "g_spScores5", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spAwards, "g_spAwards", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spVideos, "g_spVideos", "", CVAR_ARCHIVE | CVAR_ROM),
    cv!(ui_spSkill, "g_spSkill", "2", CVAR_ARCHIVE | CVAR_LATCH),
    cv!(ui_spSelection, "ui_spSelection", "", CVAR_ROM),
    cv!(ui_browserMaster, "ui_browserMaster", "0", CVAR_ARCHIVE),
    cv!(ui_browserGameType, "ui_browserGameType", "0", CVAR_ARCHIVE),
    cv!(ui_browserSortKey, "ui_browserSortKey", "4", CVAR_ARCHIVE),
    cv!(ui_browserShowFull, "ui_browserShowFull", "1", CVAR_ARCHIVE),
    cv!(ui_browserShowEmpty, "ui_browserShowEmpty", "1", CVAR_ARCHIVE),
    cv!(ui_brassTime, "cg_brassTime", "2500", CVAR_ARCHIVE),
    cv!(ui_drawCrosshair, "cg_drawCrosshair", "4", CVAR_ARCHIVE),
    cv!(ui_drawCrosshairNames, "cg_drawCrosshairNames", "1", CVAR_ARCHIVE),
    cv!(ui_marks, "cg_marks", "1", CVAR_ARCHIVE),
    cv!(ui_server1, "server1", "", CVAR_ARCHIVE),
    cv!(ui_server2, "server2", "", CVAR_ARCHIVE),
    cv!(ui_server3, "server3", "", CVAR_ARCHIVE),
    cv!(ui_server4, "server4", "", CVAR_ARCHIVE),
    cv!(ui_server5, "server5", "", CVAR_ARCHIVE),
    cv!(ui_server6, "server6", "", CVAR_ARCHIVE),
    cv!(ui_server7, "server7", "", CVAR_ARCHIVE),
    cv!(ui_server8, "server8", "", CVAR_ARCHIVE),
    cv!(ui_server9, "server9", "", CVAR_ARCHIVE),
    cv!(ui_server10, "server10", "", CVAR_ARCHIVE),
    cv!(ui_server11, "server11", "", CVAR_ARCHIVE),
    cv!(ui_server12, "server12", "", CVAR_ARCHIVE),
    cv!(ui_server13, "server13", "", CVAR_ARCHIVE),
    cv!(ui_server14, "server14", "", CVAR_ARCHIVE),
    cv!(ui_server15, "server15", "", CVAR_ARCHIVE),
    cv!(ui_server16, "server16", "", CVAR_ARCHIVE),
    cv!(ui_cdkeychecked, "ui_cdkeychecked", "0", CVAR_ROM),
];

// bk001129 - made static to avoid aliasing
static mut cvarTableSize: c_int = (std::mem::size_of::<[cvarTable_t; 47]>() / std::mem::size_of::<cvarTable_t>()) as c_int;

/*
=================
UI_RegisterCvars
=================
*/
pub unsafe extern "C" fn UI_RegisterCvars() {
    let mut i: c_int = 0;
    let mut cv: *mut cvarTable_t = addr_of_mut!(cvarTable) as *mut cvarTable_t;
    while i < cvarTableSize {
        trap_Cvar_Register((*cv).vmCvar, (*cv).cvarName, (*cv).defaultString, (*cv).cvarFlags);
        i += 1;
        cv = cv.add(1);
    }
}

/*
=================
UI_UpdateCvars
=================
*/
pub unsafe extern "C" fn UI_UpdateCvars() {
    let mut i: c_int = 0;
    let mut cv: *mut cvarTable_t = addr_of_mut!(cvarTable) as *mut cvarTable_t;
    while i < cvarTableSize {
        trap_Cvar_Update((*cv).vmCvar);
        i += 1;
        cv = cv.add(1);
    }
}
